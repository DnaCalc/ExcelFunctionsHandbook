//! Four x87 instructions in software, answering as an Intel or as an AMD processor does.
//!
//! `F2XM1`, `FYL2X`, `FPATAN` and `FPTAN` are the x87's instructions for powers of 2, logarithms,
//! arctangents and tangents. Their results have 80 bits, and the manuals do not say what the last
//! ones must be, so Intel's and AMD's processors sometimes differ there. This library gives
//! either maker's answer on any machine, in ordinary integer arithmetic.
//!
//! ```
//! use x87_models::{F80, Model, Rounding, f2xm1};
//!
//! let x = F80::from_parts(0x3ffe, 0xb8aa_3b29_5c17_f0bc);
//! let intel = f2xm1(x, Model::Intel, Rounding::Nearest).unwrap();
//! let amd = f2xm1(x, Model::Amd, Rounding::Nearest).unwrap();
//! assert_eq!(intel.to_string(), "3ffe:a61298e1e069bc98");
//! assert_eq!(amd.to_string(), "3ffe:a61298e1e069bc97");
//! ```
//!
//! # How close the models are
//!
//! * [`Model::Amd`]: no known difference from the processors we compared with, on ordinary numbers.
//! * [`Model::Intel`]: very close. About 1 result in 1,600 of `F2XM1` differs, about 1 in 22 of
//!   `FYL2X` where its number is from 7/8 to 9/8, and fewer than 1 in 20,000 elsewhere. Every
//!   difference we have seen is one ULP (unit in the last place) of the 80 bits.
//! * [`Model::Rounded`]: no processor's answer. It is the mathematical value rounded once, to
//!   compare the others with.
//!
//! The README has the counts. Anything we have not compared returns [`NotModelled`] in place of a
//! guess: zeros, infinities, NaNs, subnormal numbers, and operands outside an instruction's range.

#[allow(dead_code)]
mod soft87;

use soft87::{Exact128, Ext80};
use std::fmt;

mod c_api;

/// An 80-bit extended number, as the x87's registers hold it: a sign, a 15-bit exponent and a
/// 64-bit significand whose top bit is written out.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct F80([u8; 10]);

impl F80 {
    /// From the ten bytes that `FSTP tbyte` stores, lowest first.
    pub const fn from_bytes(bytes: [u8; 10]) -> F80 {
        F80(bytes)
    }

    /// The ten bytes that `FLD tbyte` loads, lowest first.
    pub const fn to_bytes(self) -> [u8; 10] {
        self.0
    }

    /// From the word with the sign and exponent, and the significand.
    pub fn from_parts(sign_exponent: u16, significand: u64) -> F80 {
        let mut bytes = [0; 10];
        bytes[..8].copy_from_slice(&significand.to_le_bytes());
        bytes[8..].copy_from_slice(&sign_exponent.to_le_bytes());
        F80(bytes)
    }

    /// The word with the sign (top bit) and the exponent.
    pub fn sign_exponent(self) -> u16 {
        u16::from_le_bytes([self.0[8], self.0[9]])
    }

    /// The 64-bit significand.
    pub fn significand(self) -> u64 {
        let [a, b, c, d, e, f, g, h, ..] = self.0;
        u64::from_le_bytes([a, b, c, d, e, f, g, h])
    }

    /// The same number: every `f64` fits.
    pub fn from_f64(x: f64) -> F80 {
        F80(soft87::ext_from_f64(x).0)
    }

    /// The nearest `f64`, as `FSTP qword` stores it when rounding to nearest.
    pub fn to_f64(self) -> f64 {
        soft87::ext_to_f64(&Ext80(self.0), Rounding::Nearest.control_word())
    }

    fn is_normal(self) -> bool {
        !matches!(self.sign_exponent() & 0x7fff, 0 | 0x7fff) && self.significand() >> 63 == 1
    }

    /// The exponent of the leading bit: 0 for a number from 1 up to 2.
    fn exponent(self) -> i32 {
        i32::from(self.sign_exponent() & 0x7fff) - 16383
    }

    fn is_negative(self) -> bool {
        self.sign_exponent() >> 15 == 1
    }

    fn is_one(self) -> bool {
        self.sign_exponent() & 0x7fff == 16383 && self.significand() == 1 << 63
    }
}

/// Sign and exponent, a colon, and the significand, all in hexadecimal.
impl fmt::Display for F80 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04x}:{:016x}", self.sign_exponent(), self.significand())
    }
}

impl fmt::Debug for F80 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "F80({self})")
    }
}

/// Whose answer to give.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Model {
    /// As Intel's processors answer: very close, not in every last bit.
    Intel,
    /// As AMD's processors answer: no known difference on ordinary numbers.
    Amd,
    /// The mathematical value rounded once, which no processor promises. It is formed to about
    /// 122 bits, so a value closer than that to a rounding boundary may fall on the wrong side.
    Rounded,
}

/// The x87's rounding control.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rounding {
    /// To the nearest number, and to the even one from halfway.
    Nearest,
    /// Toward minus infinity.
    Down,
    /// Toward plus infinity.
    Up,
    /// Toward zero.
    TowardZero,
}

impl Rounding {
    /// The control word with this rounding, 64-bit precision and every exception masked.
    fn control_word(self) -> u16 {
        0x033f | (self as u16) << 10
    }
}

/// The operands, or the result, lie outside what we compared with a processor.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotModelled;

impl fmt::Display for NotModelled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("operand or result outside what was compared with a processor")
    }
}

impl std::error::Error for NotModelled {}

/// `2^x - 1`, for `x` from -1 to 1.
pub fn f2xm1(x: F80, model: Model, rounding: Rounding) -> Result<F80, NotModelled> {
    if x.exponent() > 0 || x.exponent() == 0 && !x.is_one() {
        return Err(NotModelled);
    }
    if model == Model::Rounded && x.is_one() {
        return Ok(if x.is_negative() { F80::from_f64(-0.5) } else { x });
    }
    single(x, model, rounding, [soft87::intel::ext_f2xm1, soft87::amd::ext_f2xm1], soft87::exact_f2xm1)
}

/// `y * log2(x)`, for `x` above 0. This is the x87's only general logarithm: `y` = ln 2 gives ln x.
pub fn fyl2x(y: F80, x: F80, model: Model, rounding: Rounding) -> Result<F80, NotModelled> {
    if x.is_negative() || x.is_one() {
        return Err(NotModelled);
    }
    pair(y, x, model, rounding, [soft87::intel::ext_fyl2x, soft87::amd::ext_fyl2x], soft87::exact_fyl2x)
}

/// The angle of the point (`x`, `y`) in radians: the arctangent of `y / x`, in the right quadrant.
pub fn fpatan(y: F80, x: F80, model: Model, rounding: Rounding) -> Result<F80, NotModelled> {
    pair(y, x, model, rounding, [soft87::intel::ext_fpatan, soft87::amd::ext_fpatan], soft87::exact_fpatan)
}

/// The tangent of `x` radians, for `x` below 2^62 in size.
///
/// The processors reduce a large angle with a value of pi that has 66 bits, so their answers move
/// away from the true tangent as `x` grows. The Intel and AMD models do the same.
/// [`Model::Rounded`] uses enough of pi to stay with the true tangent.
pub fn fptan(x: F80, model: Model, rounding: Rounding) -> Result<F80, NotModelled> {
    if x.exponent() >= 62 {
        return Err(NotModelled);
    }
    single(x, model, rounding, [soft87::intel::ext_tan, soft87::amd::ext_tan], soft87::exact_tan)
}

fn pair(
    y: F80,
    x: F80,
    model: Model,
    rounding: Rounding,
    makers: [fn(&Ext80, &Ext80, u16) -> Ext80; 2],
    exact: fn(&Ext80, &Ext80) -> Option<Exact128>,
) -> Result<F80, NotModelled> {
    let cw = rounding.control_word();
    let (a, b) = (Ext80(y.0), Ext80(x.0));
    finish([y, x], || match model {
        Model::Intel => Some(makers[0](&a, &b, cw)),
        Model::Amd => Some(makers[1](&a, &b, cw)),
        Model::Rounded => exact(&a, &b).map(|value| value.round(cw)),
    })
}

fn single(
    x: F80,
    model: Model,
    rounding: Rounding,
    makers: [fn(&Ext80, u16) -> Ext80; 2],
    exact: fn(&Ext80) -> Option<Exact128>,
) -> Result<F80, NotModelled> {
    let cw = rounding.control_word();
    let a = Ext80(x.0);
    finish([x], || match model {
        Model::Intel => Some(makers[0](&a, cw)),
        Model::Amd => Some(makers[1](&a, cw)),
        Model::Rounded => exact(&a).map(|value| value.round(cw)),
    })
}

/// Normal numbers in, a normal number out.
fn finish<const N: usize>(operands: [F80; N], call: impl FnOnce() -> Option<Ext80>) -> Result<F80, NotModelled> {
    if !operands.iter().all(|x| x.is_normal()) {
        return Err(NotModelled);
    }
    call().map(|x| F80(x.0)).filter(|x| x.is_normal()).ok_or(NotModelled)
}

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
