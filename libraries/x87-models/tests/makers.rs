//! Results read from an Intel and an AMD processor, and what the library declines.
use x87_models::{F80, Model, NotModelled, Rounding, f2xm1, fpatan, fptan, fyl2x};

fn hex(text: &str) -> F80 {
    let (word, significand) = text.split_once(':').unwrap();
    F80::from_parts(u16::from_str_radix(word, 16).unwrap(), u64::from_str_radix(significand, 16).unwrap())
}

const N: Rounding = Rounding::Nearest;

#[test]
fn the_makers_differ_where_the_processors_do() {
    // Reported publicly for both makers (Bochs issue 763).
    let x = hex("3ffe:b8aa3b295c17f0bc");
    assert_eq!(f2xm1(x, Model::Intel, N), Ok(hex("3ffe:a61298e1e069bc98")));
    assert_eq!(f2xm1(x, Model::Amd, N), Ok(hex("3ffe:a61298e1e069bc97")));
}

#[test]
fn a_logarithm_and_an_angle_read_on_amd() {
    let ln2 = hex("3ffe:b17217f7d1cf79ac");
    let x = F80::from_f64(f64::from_bits(0x3fe6_a109_1fcc_4d0b));
    assert_eq!(fyl2x(ln2, x, Model::Amd, N), Ok(hex("bffd:b168a92b97c7ebff")));
    let y = F80::from_f64(f64::from_bits(0x3fcc_72dc_cfee_1215));
    let one = F80::from_f64(1.0);
    for rounding in [Rounding::Down, Rounding::Up] {
        assert_eq!(fpatan(y, one, Model::Amd, rounding), Ok(hex("3ffc:dff30598f2dfbef7")));
    }
    assert_eq!(fptan(hex("3ffe:bd0123d818ed720f"), Model::Amd, N), Ok(hex("3ffe:e8f417691fc553a8")));
}

#[test]
fn an_answer_that_no_processor_gives_is_declined() {
    for model in [Model::Intel, Model::Amd, Model::Rounded] {
        assert_eq!(fptan(F80::from_f64(1e19), model, N), Err(NotModelled));
    }
    assert_eq!(f2xm1(F80::from_f64(1.5), Model::Rounded, N), Err(NotModelled));
}

#[test]
fn the_rounded_value_of_small_and_special_numbers() {
    let (one, least) = (F80::from_f64(1.0), F80::from_parts(0, 1));
    let model = Model::Rounded;
    assert_eq!(f2xm1(one, model, N), Ok(one));
    assert_eq!(fyl2x(one, F80::from_f64(8.0), model, N), Ok(F80::from_f64(3.0)));
    assert_eq!(fyl2x(one, one, model, N), Ok(F80::from_f64(0.0)));
    assert_eq!(fpatan(least, F80::from_f64(3.0), model, N), Ok(F80::from_f64(0.0)));
    assert_eq!(fpatan(least, F80::from_f64(3.0), model, Rounding::Up), Ok(least));
    // ln 2 of the smallest number is more than half of it.
    assert_eq!(f2xm1(least, model, N), Ok(least));
}

/// Compares with what `examples/special.rs` wrote on a processor; returns the lines that differ.
fn misses(answers: &str, model: Model) -> Vec<&str> {
    let mut missed = Vec::new();
    for line in answers.lines().skip(1) {
        let [name, y, x, letters, first, second, _] = line.split('\t').collect::<Vec<_>>()[..] else { panic!("{line}") };
        let x = hex(x);
        let y = if y == "-" { x } else { hex(y) };
        // FPTAN leaves a 1 above its result, and nothing if the operand is too large.
        let real = if name != "FPTAN" { Ok(hex(first)) } else if second == "-" { Err(NotModelled) } else { Ok(hex(second)) };
        for letter in letters.chars() {
            let rounding = match letter {
                'n' => Rounding::Nearest,
                'd' => Rounding::Down,
                'u' => Rounding::Up,
                _ => Rounding::TowardZero,
            };
            let ours = match name {
                "F2XM1" => f2xm1(x, model, rounding),
                "FYL2X" => fyl2x(y, x, model, rounding),
                "FPATAN" => fpatan(y, x, model, rounding),
                _ => fptan(x, model, rounding),
            };
            if ours != real {
                missed.push(line);
            }
        }
    }
    missed
}

#[test]
fn special_numbers_as_amd() {
    assert_eq!(misses(include_str!("answers/amd-23.tsv"), Model::Amd), Vec::<&str>::new());
}

#[test]
fn special_numbers_as_intel() {
    let missed = misses(include_str!("answers/intel-6-207.tsv"), Model::Intel);
    // Known: an Intel processor's logarithm of a power of 2 below 1 is short of the whole number
    // by one unit in its 67th bit. The model takes the whole number.
    let (halves, others): (Vec<_>, Vec<_>) = missed.into_iter().partition(|line| {
        let x = hex(line.split('\t').nth(2).unwrap());
        line.starts_with("FYL2X") && x.sign_exponent() < 0x3fff && x.significand().is_power_of_two()
    });
    assert_eq!((halves.len(), others.len()), (653, 20), "{others:#?}");
}

#[test]
fn the_rounded_value_follows_the_true_tangent() {
    let x = F80::from_f64(1e15);
    let true_tangent = fptan(x, Model::Rounded, N).unwrap().to_f64();
    assert!((true_tangent - 1e15f64.tan()).abs() < 1e-12);
    assert_ne!(fptan(x, Model::Amd, N).unwrap().to_f64(), true_tangent);
}
