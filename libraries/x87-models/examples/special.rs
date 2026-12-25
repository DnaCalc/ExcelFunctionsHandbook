//! Asks this computer's own processor what the eight instructions give for the special numbers:
//! zeros, infinities, NaNs, encodings that mean nothing, subnormal numbers, and the edges of each
//! instruction's range. Writes one line for each instruction, operands and answer.
//! `cargo run --release --example special > answers.tsv`

#[cfg(target_arch = "x86_64")]
fn main() {
    special::all();
}

#[cfg(not(target_arch = "x86_64"))]
fn main() {
    eprintln!("Only an x86-64 processor has these instructions.");
}

#[cfg(target_arch = "x86_64")]
mod special {
    use std::{arch::asm, fmt::Write};
    use x87_models::F80;

    /// Sign and exponent (positive) and significand; each is asked with both signs.
    const NUMBERS: [(u16, u64); 41] = [
        (0, 0),                               // zero
        (0, 1),                               // the smallest subnormal numbers
        (0, 3),
        (0, 0x4000_0000_0000_0000),
        (0, 0x5555_5555_5555_5555),
        (0, 0x7fff_ffff_ffff_ffff),           // the largest subnormal number
        (0, 0x8000_0000_0000_0000),           // the same as the smallest normal number, written otherwise
        (0, 0xffff_ffff_ffff_ffff),
        (1, 0x8000_0000_0000_0000),           // the smallest normal numbers
        (1, 0x8000_0000_0000_0001),
        (2, 0xc000_0000_0000_0000),
        (0x0040, 0x8000_0000_0000_0000),
        (0x3fbd, 0xffff_ffff_ffff_ffff),      // below 2^-65
        (0x3fff - 32, 0x8000_0000_0000_0000), // 2^-32
        (0x3ffe, 0x8000_0000_0000_0000),      // 1/2
        (0x3ffe, 0xc90f_daa2_2168_c235),      // pi/4
        (0x3ffe, 0xffff_ffff_ffff_ffff),      // 1 and its neighbours
        (0x3fff, 0x8000_0000_0000_0000),
        (0x3fff, 0x8000_0000_0000_0001),
        (0x3fff, 0xc90f_daa2_2168_c235),      // pi/2
        (0x4000, 0x8000_0000_0000_0000),      // 2
        (0x4000, 0xc90f_daa2_2168_c235),      // pi
        (0x4000, 0xffff_ffff_ffff_ffff),
        (0x403d, 0xffff_ffff_ffff_ffff),      // below 2^63, the end of the trigonometric range
        (0x403e, 0x8000_0000_0000_0000),
        (0x403e, 0x8000_0000_0000_0001),
        (0x7ffd, 0x8000_0000_0000_0000),
        (0x7ffe, 0x8000_0000_0000_0000),
        (0x7ffe, 0xffff_ffff_ffff_ffff),      // the largest number
        (0x7fff, 0x8000_0000_0000_0000),      // infinity
        (0x7fff, 0xc000_0000_0000_0000),      // quiet NaNs; with a minus sign the first is the "indefinite"
        (0x7fff, 0xc000_0000_0000_1234),
        (0x7fff, 0xffff_ffff_ffff_ffff),
        (0x7fff, 0x8000_0000_0000_0001),      // signalling NaNs
        (0x7fff, 0xa000_0000_0000_5678),
        (0x7fff, 0x0000_0000_0000_0000),      // no longer valid since the 80387: an infinity,
        (0x7fff, 0x4000_0000_0000_0000),      // NaNs,
        (0x7fff, 0x0000_0000_0000_0001),
        (0x3fff, 0x4000_0000_0000_0000),      // numbers
        (0x0001, 0x7fff_ffff_ffff_ffff),
        (0x3fff, 0x0000_0000_0000_0000),      // and a zero without the leading bit
    ];

    /// SplitMix64.
    struct Random(u64);

    impl Random {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let z = (self.0 ^ self.0 >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            let z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ z >> 31
        }

        /// Any length from one bit to 63, so that small subnormal numbers come up as well.
        fn subnormal(&mut self) -> F80 {
            let (word, bits) = (self.next(), self.next());
            F80::from_parts((word as u16) & 0x8000, bits >> 1 >> (word >> 16) % 63)
        }

        fn normal(&mut self, low: u16, high: u16) -> F80 {
            let word = self.next();
            F80::from_parts((word as u16) & 0x8000 | low + (word >> 16) as u16 % (high - low + 1), self.next() | 1 << 63)
        }
    }

    /// The top of the stack, the place below it, and the status word.
    type Answer = (F80, F80, u16);

    macro_rules! instruction {
        ($name:ident, $code:literal) => {
            /// `y` goes to ST(1) and `x` to ST(0).
            fn $name(y: F80, x: F80, rounding: u16) -> Answer {
                let (y, x, mut top, mut below) = (y.to_bytes(), x.to_bytes(), [0u8; 10], [0u8; 10]);
                let (control, mut saved, mut status) = (0x033f_u16 | rounding << 10, 0_u16, 0_u16);
                // SAFETY: the stack is empty before and after, and the control word is put back.
                unsafe {
                    asm!(
                        "fnstcw word ptr [{saved}]", "fninit", "fldcw word ptr [{control}]",
                        "fldz", "fld tbyte ptr [{y}]", "fld tbyte ptr [{x}]",
                        $code,
                        "fnstsw word ptr [{status}]",
                        "fstp tbyte ptr [{top}]", "fstp tbyte ptr [{below}]",
                        "fninit", "fldcw word ptr [{saved}]",
                        saved = in(reg) &mut saved, control = in(reg) &control, status = in(reg) &mut status,
                        y = in(reg) &y, x = in(reg) &x, top = in(reg) &mut top, below = in(reg) &mut below,
                        out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
                        out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
                    );
                }
                (F80::from_bytes(top), F80::from_bytes(below), status)
            }
        };
    }
    instruction!(f2xm1, "f2xm1");
    instruction!(fyl2x, "fyl2x");
    instruction!(fyl2xp1, "fyl2xp1");
    instruction!(fpatan, "fpatan");
    instruction!(fptan, "fptan");
    instruction!(fsin, "fsin");
    instruction!(fcos, "fcos");
    instruction!(fsincos, "fsincos");

    type Ask = fn(F80, F80, u16) -> Answer;
    const ONE: [(&str, Ask, bool); 5] =
        [("F2XM1", f2xm1, false), ("FPTAN", fptan, true), ("FSIN", fsin, false), ("FCOS", fcos, false), ("FSINCOS", fsincos, true)];
    const TWO: [(&str, Ask); 3] = [("FYL2X", fyl2x), ("FYL2XP1", fyl2xp1), ("FPATAN", fpatan)];

    /// C1, C2 and the six exceptions. The manuals leave C0 and C3 undefined.
    const STATUS: u16 = 0x063f;
    const C2: u16 = 0x0400;

    pub fn all() {
        let mut out = String::from("instruction\ty\tx\trounding\tresult\tsecond result\tstatus\n");
        let numbers: Vec<F80> =
            NUMBERS.iter().flat_map(|&(word, bits)| [word, word | 0x8000].map(|word| F80::from_parts(word, bits))).collect();
        let unused = F80::from_f64(1.0);
        let mut random = Random(20_261_225);
        for (name, ask, pushes) in ONE {
            let mut xs = numbers.clone();
            for _ in 0..200 {
                xs.push(random.subnormal());
                xs.push(random.normal(1, 70));
            }
            for x in xs {
                line(&mut out, name, None, x, |rounding| ask(unused, x, rounding), pushes);
            }
        }
        for (name, ask) in TWO {
            let mut pairs: Vec<_> = numbers.iter().flat_map(|&y| numbers.iter().map(move |&x| (y, x))).collect();
            for _ in 0..400 {
                pairs.push((random.subnormal(), random.subnormal()));
                pairs.push((random.subnormal(), random.normal(0x3fff - 80, 0x3fff + 80)));
                pairs.push((random.normal(0x3fff - 80, 0x3fff + 80), random.subnormal()));
                // Results about the smallest and the largest numbers.
                pairs.push((random.normal(1, 80), random.normal(0x3fff - 80, 0x3fff + 80)));
                pairs.push((random.normal(0x7fff - 80, 0x7ffe), random.normal(0x3fff - 80, 0x3fff + 80)));
                pairs.push((random.normal(1, 0x7ffe), random.normal(1, 0x7ffe)));
            }
            for (y, x) in pairs {
                line(&mut out, name, Some(y), x, |rounding| ask(y, x, rounding), false);
            }
        }
        print!("{out}");
        eprintln!("{} lines", out.lines().count() - 1);
    }

    /// Roundings (n nearest, d down, u up, z toward zero) with the same answer share a line.
    fn line(out: &mut String, name: &str, y: Option<F80>, x: F80, ask: impl Fn(u16) -> Answer, pushes: bool) {
        let mut answers: Vec<(String, String)> = Vec::new();
        for (rounding, letter) in "nduz".chars().enumerate() {
            let (top, below, status) = ask(rounding as u16);
            let second = if pushes && status & C2 == 0 { below.to_string() } else { "-".into() };
            let answer = format!("{top}\t{second}\t{:03x}", status & STATUS);
            match answers.iter_mut().find(|(_, known)| *known == answer) {
                Some((letters, _)) => letters.push(letter),
                None => answers.push((letter.into(), answer)),
            }
        }
        let y = y.map_or("-".into(), |y| y.to_string());
        for (letters, answer) in answers {
            writeln!(out, "{name}\t{y}\t{x}\t{letters}\t{answer}").unwrap();
        }
    }
}
