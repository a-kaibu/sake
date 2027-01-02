//! `ImageNtHeader` (dbghelp)。

use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

/// `ImageNtHeader(基底)`: 基底の `MZ` の見出しが指す `PE\0\0` の番地。
///
/// NULL の基底、見出しが合わない、読めない番地なら NULL で ERROR_BAD_EXE_FORMAT。あれば最後のエラーは変えない (guest/imageview.golden の
/// headers.*)。
///
/// # Errors
/// メモリを読む途中の、番地に触れる以外の失敗。
pub fn image_nt_header(mut guest: Guest<'_>, (base,): (Va,)) -> Result<Answer, Halt> {
    match found(&mut guest, base) {
        Ok(0) | Err(Halt::Fault(_)) => Ok(Answer::fail(WinError::BAD_EXE_FORMAT, 0)),
        Ok(at) => Ok(Answer::new(at)),
        Err(halt) => Err(halt),
    }
}

/// `PE` の見出しの番地。合わなければ 0。
fn found(guest: &mut Guest<'_>, base: Va) -> Result<u32, Halt> {
    if base.get() == 0 || guest.read::<2>(base)? != *b"MZ" {
        return Ok(0);
    }
    let offset = u32::from_le_bytes(guest.read(base.wrapping_add(0x3C))?);
    let at = base.wrapping_add(offset);
    Ok(if guest.read::<4>(at)? == *b"PE\0\0" { at.get() } else { 0 })
}

#[cfg(test)]
mod tests;
