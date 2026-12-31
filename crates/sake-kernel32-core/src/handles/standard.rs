//! 標準のハンドル (kernel32 の `GetStdHandle`・`SetStdHandle`)。Windows 実機との照合は guest/pipe.c と guest/headless.c の縦断試験。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_winapi::args::Number;
use sake_winapi::error::{INVALID_HANDLE_VALUE, WinError};
use sake_winapi::step::{Answer, Halt};

use super::Handle;
use crate::word::{FALSE, TRUE};

const STD_INPUT_HANDLE: u32 = 0xFFFF_FFF6;
const STD_OUTPUT_HANDLE: u32 = 0xFFFF_FFF5;
const STD_ERROR_HANDLE: u32 = 0xFFFF_FFF4;

/// 標準のハンドルの触る所。入力・出力・誤りの順。
pub trait StandardHandles {
    /// 呼んだプロセスの標準のハンドル。
    fn standard(&mut self) -> &mut [Handle; 3];
}

/// # 契約
/// - 後: STD_INPUT_HANDLE・STD_OUTPUT_HANDLE・STD_ERROR_HANDLE が 0・1・2 @kani(standard_handles_are_kept_apart) @test(sake::guests pipe::the_default_host_matches_windows)
const fn std_slot(which: u32) -> Option<usize> {
    match which {
        STD_INPUT_HANDLE => Some(0),
        STD_OUTPUT_HANDLE => Some(1),
        STD_ERROR_HANDLE => Some(2),
        _ => None,
    }
}

/// `GetStdHandle(nStdHandle)`: その標準のハンドル。三つでない番号は ERROR_INVALID_HANDLE で INVALID_HANDLE_VALUE。
///
/// # Errors
/// なし (形を揃えるための型)。
pub fn get_std_handle(state: &mut dyn StandardHandles, (which,): (Number,)) -> Result<Answer, Halt> {
    Ok(match std_slot(which.0).and_then(|slot| state.standard().get(slot)) {
        Some(handle) => Answer::new(handle.0),
        None => Answer::fail(WinError::INVALID_HANDLE, INVALID_HANDLE_VALUE),
    })
}

/// `SetStdHandle(nStdHandle, hHandle)`: その標準のハンドルを置き換える。三つでない番号は ERROR_INVALID_HANDLE。
///
/// # Errors
/// なし (形を揃えるための型)。
pub fn set_std_handle(state: &mut dyn StandardHandles, (which, handle): (Number, Handle)) -> Result<Answer, Halt> {
    Ok(match std_slot(which.0).and_then(|slot| state.standard().get_mut(slot)) {
        Some(slot) => {
            *slot = handle;
            Answer::new(TRUE)
        }
        None => Answer::fail(WinError::INVALID_HANDLE, FALSE),
    })
}
