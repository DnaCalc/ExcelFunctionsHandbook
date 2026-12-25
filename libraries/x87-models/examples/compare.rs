//! Asks this computer's own processor and counts how often each model gives the same 80 bits.
//! `cargo run --release --example compare [numbers per line, default 1000000] [seed]`

#[cfg(target_arch = "x86_64")]
fn main() {
    let mut args = std::env::args().skip(1);
    let count = args.next().map_or(1_000_000, |text| text.parse().expect("how many numbers"));
    let seed = args.next().map_or(1, |text| text.parse().expect("a seed"));
    compare::all(count, seed);
}

#[cfg(not(target_arch = "x86_64"))]
fn main() {
    eprintln!("Only an x86-64 processor has these instructions to compare with.");
}

#[cfg(target_arch = "x86_64")]
mod compare {
    use std::arch::asm;
    use x87_models::{F80, Model, NotModelled, Rounding, f2xm1, fpatan, fptan, fyl2x};

    const MODELS: [Model; 3] = [Model::Intel, Model::Amd, Model::Rounded];
    const ROUNDINGS: [Rounding; 4] = [Rounding::Nearest, Rounding::Down, Rounding::Up, Rounding::TowardZero];

    /// SplitMix64.
    struct Random(u64);

    impl Random {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let z = (self.0 ^ self.0 >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            let z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ z >> 31
        }

        /// A number with its leading bit from 2^low to 2^high, each power equally often.
        fn between(&mut self, low: i32, high: i32, signed: bool) -> F80 {
            let exponent = low + (self.next() % (high - low + 1) as u64) as i32;
            let sign = if signed { (self.next() as u16) & 0x8000 } else { 0 };
            F80::from_parts(sign | (exponent + 16383) as u16, self.next() | 1 << 63)
        }

        /// From 7/8 to 9/8, where a logarithm is hardest.
        fn near_one(&mut self) -> F80 {
            let low = self.next();
            if low & 1 == 0 {
                F80::from_parts(0x3ffe, 0xe000_0000_0000_0000 | low >> 3)
            } else {
                F80::from_parts(0x3fff, 0x8000_0000_0000_0000 | low >> 4)
            }
        }
    }

    macro_rules! instruction {
        ($name:ident, $($code:literal),+) => {
            /// `y` goes to ST(1) and `x` to ST(0).
            fn $name(y: F80, x: F80, rounding: Rounding) -> F80 {
                let (y, x, mut result) = (y.to_bytes(), x.to_bytes(), [0u8; 10]);
                let control = 0x033f_u16 | (rounding as u16) << 10;
                let mut saved = 0_u16;
                // SAFETY: the stack is left as it was found and the control word is put back.
                unsafe {
                    asm!(
                        "fnstcw word ptr [{saved}]", "fldcw word ptr [{control}]",
                        "fld tbyte ptr [{y}]", "fld tbyte ptr [{x}]",
                        $($code,)+
                        "fstp tbyte ptr [{result}]", "fldcw word ptr [{saved}]",
                        saved = in(reg) &mut saved, control = in(reg) &control,
                        y = in(reg) &y, x = in(reg) &x, result = in(reg) &mut result,
                        out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
                        out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
                    );
                }
                F80::from_bytes(result)
            }
        };
    }
    instruction!(run_f2xm1, "f2xm1", "fstp st(1)");
    instruction!(run_fyl2x, "fyl2x");
    instruction!(run_fpatan, "fpatan");
    instruction!(run_fptan, "fptan", "fstp st(0)", "fstp st(1)");

    type Draw = fn(&mut Random) -> (F80, F80);
    type Ask = fn(F80, F80, Rounding) -> F80;
    type Answer = fn(F80, F80, Model, Rounding) -> Result<F80, NotModelled>;

    const LINES: [(&str, Draw, Ask, Answer); 6] = [
        ("F2XM1, 2^-20 to 1", |r| (F80::from_f64(1.0), r.between(-20, -1, true)), run_f2xm1, |_, x, m, r| f2xm1(x, m, r)),
        ("FYL2X, any size", |r| (r.between(-30, 30, true), r.between(-1000, 1000, false)), run_fyl2x, fyl2x),
        ("FYL2X, 7/8 to 9/8", |r| (F80::from_f64(1.0), r.near_one()), run_fyl2x, fyl2x),
        ("FPATAN, all quadrants", |r| (r.between(-10, 10, true), r.between(-10, 10, true)), run_fpatan, fpatan),
        ("FPTAN, 2^-20 to pi/4", |r| (F80::from_f64(1.0), r.between(-20, -1, true)), run_fptan, |_, x, m, r| fptan(x, m, r)),
        ("FPTAN, 1 to 2^40", |r| (F80::from_f64(1.0), r.between(0, 40, true)), run_fptan, |_, x, m, r| fptan(x, m, r)),
    ];

    pub fn all(count: u64, seed: u64) {
        println!("{}", processor());
        println!("Results that differ from this processor, of {} each ({count} numbers, four roundings)", count * 4);
        println!("{:<24}{:>12}{:>12} {:>16}", "", "Intel", "AMD", "Rounded");
        std::thread::scope(|scope| {
            let running: Vec<_> = LINES
                .iter()
                .enumerate()
                .map(|(at, line)| scope.spawn(move || misses(line, count, seed.wrapping_mul(1_000_003) + at as u64)))
                .collect();
            let mut furthest = [0; 3];
            for (line, counted) in LINES.iter().zip(running) {
                let ([intel, amd, rounded], steps) = counted.join().unwrap();
                println!("{:<24}{intel:>12}{amd:>12} {rounded:>16}", line.0);
                furthest = [0, 1, 2].map(|at| steps[at].max(furthest[at]));
            }
            println!("{:<24}{:>12}{:>12} {:>16}", "Furthest off, in steps", furthest[0], furthest[1], furthest[2]);
        });
    }

    fn misses((name, draw, ask, answer): &(&str, Draw, Ask, Answer), count: u64, seed: u64) -> ([u64; 3], [u128; 3]) {
        let mut random = Random(seed);
        let (mut missed, mut furthest) = ([0; 3], [0; 3]);
        for _ in 0..count {
            let (y, x) = draw(&mut random);
            for rounding in ROUNDINGS {
                let real = ask(y, x, rounding);
                for (at, model) in MODELS.into_iter().enumerate() {
                    let ours = answer(y, x, model, rounding).unwrap_or_else(|_| panic!("{name}: {y} {x} declined"));
                    missed[at] += u64::from(ours != real);
                    furthest[at] = furthest[at].max(steps(ours, real));
                }
            }
        }
        (missed, furthest)
    }

    /// How many 80-bit numbers apart two results are; the largest count if their signs differ.
    fn steps(a: F80, b: F80) -> u128 {
        let place = |x: F80| u128::from(x.sign_exponent() & 0x7fff) << 63 | u128::from(x.significand() << 1 >> 1);
        if (a.sign_exponent() ^ b.sign_exponent()) >> 15 == 1 { u128::MAX } else { place(a).abs_diff(place(b)) }
    }

    fn processor() -> String {
        let id = std::arch::x86_64::__cpuid(0);
        let maker: Vec<u8> = [id.ebx, id.edx, id.ecx].iter().flat_map(|part| part.to_le_bytes()).collect();
        let version = std::arch::x86_64::__cpuid(1).eax;
        let family = (version >> 8 & 15) + if version >> 8 & 15 == 15 { version >> 20 & 255 } else { 0 };
        let model = (version >> 4 & 15) | (version >> 16 & 15) << 4;
        format!("{}, family {family}, model {model}", String::from_utf8_lossy(&maker))
    }
}
