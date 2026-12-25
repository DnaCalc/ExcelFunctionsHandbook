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
fn what_was_not_compared_is_declined() {
    let one = F80::from_f64(1.0);
    for model in [Model::Intel, Model::Amd, Model::Rounded] {
        for odd in [0.0, f64::NAN, f64::INFINITY].map(F80::from_f64) {
            assert_eq!(f2xm1(odd, model, N), Err(NotModelled));
            assert_eq!(fyl2x(one, odd, model, N), Err(NotModelled));
            assert_eq!(fpatan(odd, one, model, N), Err(NotModelled));
            assert_eq!(fptan(odd, model, N), Err(NotModelled));
        }
        assert_eq!(f2xm1(F80::from_f64(1.5), model, N), Err(NotModelled));
        assert_eq!(fyl2x(one, F80::from_f64(-2.0), model, N), Err(NotModelled));
        assert_eq!(fptan(F80::from_f64(1e19), model, N), Err(NotModelled));
        // y / x below the smallest normal number.
        assert_eq!(fpatan(F80::from_parts(1, 1 << 63), F80::from_f64(4.0), model, N), Err(NotModelled));
        assert_eq!(f2xm1(one, model, N), Ok(one));
        assert_eq!(fyl2x(one, F80::from_f64(8.0), model, N), Ok(F80::from_f64(3.0)));
    }
}

#[test]
fn the_rounded_value_follows_the_true_tangent() {
    let x = F80::from_f64(1e15);
    let true_tangent = fptan(x, Model::Rounded, N).unwrap().to_f64();
    assert!((true_tangent - 1e15f64.tan()).abs() < 1e-12);
    assert_ne!(fptan(x, Model::Amd, N).unwrap().to_f64(), true_tangent);
}
