//! The same four functions for C and for WebAssembly; `include/x87_models.h` describes them.
use crate::{F80, Model, NotModelled, Rounding};

fn settings(model: i32, rounding: i32) -> Option<(Model, Rounding)> {
    let model = [Model::Intel, Model::Amd, Model::Rounded].get(usize::try_from(model).ok()?).copied()?;
    let all = [Rounding::Nearest, Rounding::Down, Rounding::Up, Rounding::TowardZero];
    Some((model, all.get(usize::try_from(rounding).ok()?).copied()?))
}

/// # Safety
/// Each pointer must be null or point to ten bytes.
unsafe fn call<const N: usize>(
    operands: [*const [u8; 10]; N],
    model: i32,
    rounding: i32,
    result: *mut [u8; 10],
    function: impl FnOnce([F80; N], Model, Rounding) -> Result<F80, NotModelled>,
) -> i32 {
    let Some((model, rounding)) = settings(model, rounding) else { return 2 };
    if result.is_null() || operands.iter().any(|x| x.is_null()) {
        return 2;
    }
    // SAFETY: none is null, and the caller vouches for ten bytes behind each.
    let operands = operands.map(|x| F80::from_bytes(unsafe { x.read() }));
    match function(operands, model, rounding) {
        Ok(value) => {
            // SAFETY: as above.
            unsafe { result.write(value.to_bytes()) };
            0
        }
        Err(NotModelled) => 1,
    }
}

macro_rules! export {
    ($name:ident, $function:ident, $($operand:ident),+) => {
        /// # Safety
        /// Each pointer must be null or point to ten bytes.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($operand: *const [u8; 10],)+ model: i32, rounding: i32, result: *mut [u8; 10]) -> i32 {
            // SAFETY: the caller's promise is the same.
            unsafe { call([$($operand),+], model, rounding, result, |[$($operand),+], model, rounding| crate::$function($($operand,)+ model, rounding)) }
        }
    };
}

export!(x87_f2xm1, f2xm1, x);
export!(x87_fyl2x, fyl2x, y, x);
export!(x87_fpatan, fpatan, y, x);
export!(x87_fptan, fptan, x);

/// Thirty bytes for a page's script to put two operands and a result in.
#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub extern "C" fn x87_scratch() -> *mut u8 {
    static mut SCRATCH: [u8; 30] = [0; 30];
    &raw mut SCRATCH as *mut u8
}
