//! What the instructions give outside the ordinary numbers: NaNs, encodings that are not valid
//! any more, zeros, infinities, operands out of range, and results too small for a normal number.
//! `examples/special.rs` asks a processor for all of these.
//!
//! The models answer for normal results only. A smaller one is reached by scaling: the operand is
//! enlarged by a power of 2, the model gives the 64 bits, and they are rounded where the smaller
//! number ends. Rounding twice would be wrong, so the first is a cut, and a second call tells
//! whether anything was cut off.
use crate::{F80, Rounding};

/// The answer to an invalid operation: a quiet NaN with a minus sign.
pub const INDEFINITE: F80 = F80([0, 0, 0, 0, 0, 0, 0, 0xc0, 0xff, 0xff]);
const LEADING: u64 = 1 << 63;
const QUIET: u64 = 1 << 62;

impl F80 {
    fn biased(self) -> u16 {
        self.sign_exponent() & 0x7fff
    }

    /// Without the leading bit that every number but a zero or a subnormal must have.
    fn is_invalid(self) -> bool {
        self.biased() != 0 && self.significand() & LEADING == 0
    }

    fn is_nan(self) -> bool {
        self.biased() == 0x7fff && self.significand() > LEADING
    }

    pub(crate) fn is_infinite(self) -> bool {
        self.biased() == 0x7fff && self.significand() == LEADING
    }

    pub(crate) fn is_zero(self) -> bool {
        self.biased() == 0 && self.significand() == 0
    }

    /// The exponent of the leading bit of a finite number other than 0, subnormal or not.
    pub(crate) fn power(self) -> i32 {
        i32::from(self.biased().max(1)) - 16383 - self.significand().leading_zeros() as i32
    }

    /// A finite number other than 0, times the power of 2 that puts its leading bit at `power`.
    pub(crate) fn moved_to(self, power: i32) -> F80 {
        let sign = self.sign_exponent() & 0x8000;
        F80::from_parts(sign | (power + 16383) as u16, self.significand() << self.significand().leading_zeros())
    }
}

/// The answer if an operand is invalid or a NaN.
pub fn nan(operands: &[F80]) -> Option<F80> {
    if operands.iter().any(|x| x.is_invalid()) {
        return Some(INDEFINITE);
    }
    let is_quiet = |x: &F80| x.significand() & QUIET != 0;
    let nans = || operands.iter().copied().filter(|x| x.is_nan());
    // A quiet NaN goes before a signalling one, then the larger significand, then the plus sign.
    let chosen = nans().max_by_key(|x| (is_quiet(x), x.significand(), !x.is_negative()))?;
    Some(F80::from_parts(chosen.sign_exponent(), chosen.significand() | QUIET))
}

/// A result of `call` times 2^-`down`, rounded once.
pub fn scaled(call: impl Fn(Rounding) -> F80, down: i32, rounding: Rounding) -> F80 {
    let direct = call(rounding);
    if down == 0 {
        return direct;
    }
    let sign = direct.sign_exponent() & 0x8000;
    match direct.power() - down {
        16384.. => {
            let stays = match rounding {
                Rounding::Nearest => false,
                Rounding::Down => sign == 0,
                Rounding::Up => sign != 0,
                Rounding::TowardZero => true,
            };
            return if stays { F80::from_parts(sign | 0x7ffe, u64::MAX) } else { F80::from_parts(sign | 0x7fff, LEADING) };
        }
        power @ -16382.. => return direct.moved_to(power),
        _ => {}
    }
    let cut = call(Rounding::TowardZero);
    let negative = cut.is_negative();
    let away = call(if negative { Rounding::Down } else { Rounding::Up });
    let gone = (-16382 - (cut.power() - down)).min(65) as u32;
    let whole = u128::from(cut.significand()) << 64;
    let (kept, rest) = ((whole >> gone >> 64) as u64, whole >> gone << 64 | (whole & ((1 << gone) - 1)) | u128::from(cut != away));
    let half = 1_u128 << 127;
    let up = match rounding {
        Rounding::Nearest => rest > half || rest == half && kept & 1 == 1,
        Rounding::Down => negative && rest != 0,
        Rounding::Up => !negative && rest != 0,
        Rounding::TowardZero => false,
    };
    let significand = kept + u64::from(up);
    // Rounded up to the leading bit, it is the smallest normal number.
    F80::from_parts(cut.sign_exponent() & 0x8000 | (significand >> 63) as u16, significand)
}
