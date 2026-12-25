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
//! * [`Model::Intel`]: no known difference for `FYL2X` on ordinary numbers. The others are very
//!   close: about 1 result in 1,600 of `F2XM1` differs, and fewer than 1 in 100,000 of the rest. Every
//!   difference we have seen is one ULP (unit in the last place) of the 80 bits.
//! * [`Model::Rounded`]: no processor's answer. It is the mathematical value rounded once, to
//!   compare the others with.
//!
//! The README has the counts. Zeros, infinities, NaNs, invalid encodings and subnormal numbers are
//! covered as well. Where the processors give no answer, a call returns [`NotModelled`].

#[allow(dead_code)]
mod soft87;
mod special;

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
    /// As Intel's processors answer: very close, and `FYL2X` without a known difference.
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

/// There is no answer to give: the processors have none, or [`Model::Rounded`] has none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotModelled;

impl fmt::Display for NotModelled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("operand outside the range of the instruction")
    }
}

impl std::error::Error for NotModelled {}

/// `2^x - 1`, for `x` from -1 to 1. The processors return a larger `x` unchanged, and minus
/// infinity gives -1; [`Model::Rounded`] declines those.
pub fn f2xm1(x: F80, model: Model, rounding: Rounding) -> Result<F80, NotModelled> {
    if let Some(answer) = special::nan(&[x]) {
        return Ok(answer);
    }
    if x.is_infinite() && x.is_negative() {
        return Ok(F80::from_f64(-1.0));
    }
    if x.is_zero() || x.is_infinite() {
        return Ok(x);
    }
    if x.power() > 0 || x.power() == 0 && !x.is_one() {
        return if model == Model::Rounded { Err(NotModelled) } else { Ok(x) };
    }
    // AMD's processors do form the 1, and fall just short of it if rounding down.
    if x.is_one() && (model != Model::Amd || x.is_negative()) {
        return Ok(if x.is_negative() { F80::from_f64(-0.5) } else { x });
    }
    // So far down the result is x ln 2, which can be scaled.
    let to = if x.power() < SMALL { SMALL } else { x.power() };
    let moved = x.moved_to(to);
    let call = single(moved, model, [soft87::intel::ext_f2xm1, soft87::amd::ext_f2xm1], soft87::exact_f2xm1);
    Ok(special::scaled(call, to - x.power(), rounding))
}

/// `y * log2(x)`. This is the x87's only general logarithm: `y` = ln 2 gives ln x.
/// An `x` below 0 gives the NaN of an invalid operation.
pub fn fyl2x(y: F80, x: F80, model: Model, rounding: Rounding) -> Result<F80, NotModelled> {
    if let Some(answer) = special::nan(&[y, x]) {
        return Ok(answer);
    }
    let ordinary = |v: F80| !v.is_zero() && !v.is_infinite();
    if !ordinary(y) || !ordinary(x) || x.is_negative() || x.is_one() {
        return Ok(F80(soft87::ext_fyl2x(&Ext80(y.0), &Ext80(x.0), rounding.control_word()).0));
    }
    // The result can lie outside the range where the model's own does not.
    let to = y.power().clamp(-16000, 16000);
    let call = pair(y.moved_to(to), x, model, [soft87::intel::ext_fyl2x, soft87::amd::ext_fyl2x], soft87::exact_fyl2x);
    Ok(special::scaled(call, to - y.power(), rounding))
}

/// The angle of the point (`x`, `y`) in radians: the arctangent of `y / x`, in the right quadrant.
pub fn fpatan(y: F80, x: F80, model: Model, rounding: Rounding) -> Result<F80, NotModelled> {
    if let Some(answer) = special::nan(&[y, x]) {
        return Ok(answer);
    }
    let ordinary = |v: F80| !v.is_zero() && !v.is_infinite();
    if !ordinary(y) || !ordinary(x) {
        return Ok(F80(soft87::ext_fpatan(&Ext80(y.0), &Ext80(x.0), rounding.control_word()).0));
    }
    // Only y / x counts. If it is very small and x above 0, it is the result, and can be scaled.
    let ratio = y.power() - x.power();
    let to = if ratio < SMALL && !x.is_negative() { SMALL } else { ratio };
    let (y, x) = if to.abs() < 16000 { (y.moved_to(to), x.moved_to(0)) } else { (y, x) };
    let call = pair(y, x, model, [soft87::intel::ext_fpatan, soft87::amd::ext_fpatan], soft87::exact_fpatan);
    Ok(special::scaled(call, to - ratio, rounding))
}

/// The tangent of `x` radians, for `x` below 2^63 in size. From there on the processors give no
/// answer, and this declines; the Intel model declines from 2^62.
///
/// The processors reduce a large angle with a value of pi that has 66 bits, so their answers move
/// away from the true tangent as `x` grows. The Intel and AMD models do the same.
/// [`Model::Rounded`] uses enough of pi to stay with the true tangent.
pub fn fptan(x: F80, model: Model, rounding: Rounding) -> Result<F80, NotModelled> {
    if let Some(answer) = special::nan(&[x]) {
        return Ok(answer);
    }
    if x.is_infinite() {
        return Ok(special::INDEFINITE);
    }
    if x.is_zero() {
        return Ok(x);
    }
    // The Intel model's reduction does not reach the last power of 2.
    if x.power() >= if model == Model::Intel { 62 } else { 63 } {
        return Err(NotModelled);
    }
    let to = if x.power() < SMALL { SMALL } else { x.power() };
    let call = single(x.moved_to(to), model, [soft87::intel::ext_tan, soft87::amd::ext_tan], soft87::exact_tan);
    Ok(special::scaled(call, to - x.power(), rounding))
}

/// The leading bit of numbers so small that `2^x - 1`, the tangent and the arctangent can be
/// scaled by powers of 2.
const SMALL: i32 = -200;

fn pair(
    y: F80,
    x: F80,
    model: Model,
    makers: [fn(&Ext80, &Ext80, u16) -> Ext80; 2],
    exact: fn(&Ext80, &Ext80) -> Option<Exact128>,
) -> impl Fn(Rounding) -> F80 {
    let (a, b) = (Ext80(y.0), Ext80(x.0));
    move |rounding| {
        let cw = rounding.control_word();
        F80(match model {
            Model::Rounded if let Some(value) = exact(&a, &b) => value.round(cw).0,
            Model::Intel => makers[0](&a, &b, cw).0,
            _ => makers[1](&a, &b, cw).0,
        })
    }
}

fn single(
    x: F80,
    model: Model,
    makers: [fn(&Ext80, u16) -> Ext80; 2],
    exact: fn(&Ext80) -> Option<Exact128>,
) -> impl Fn(Rounding) -> F80 {
    let a = Ext80(x.0);
    move |rounding| {
        let cw = rounding.control_word();
        F80(match model {
            Model::Rounded if let Some(value) = exact(&a) => value.round(cw).0,
            Model::Intel => makers[0](&a, cw).0,
            _ => makers[1](&a, cw).0,
        })
    }
}

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
