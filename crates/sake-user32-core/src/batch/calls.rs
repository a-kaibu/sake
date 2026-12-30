//! まとめて窓を動かす束に覚える関数 (user32 の `BeginDeferWindowPos`・`DeferWindowPos`)。

#[cfg(test)]
mod tests;

use sake_core::end::{Broken, Case};
use sake_winapi::args::{Coord, Extent, Flags, Hwnd, Number};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use super::{Batches, Deferred};
use crate::cases::User32Case;
use crate::windows::Windows;

/// 束に覚える処理の関数に貸す状態。
pub struct View<'a> {
    /// まだ終えていない束。
    pub batches: &'a mut Batches<Deferred>,
    /// ウィンドウの表。
    pub windows: &'a Windows,
}

/// `BeginDeferWindowPos`。`count` は覚える数の見込みで、超えて覚えてもハンドルは変わらない。
///
/// # Errors
///
/// ハンドルの番号が尽きたとき。
///
/// # 契約
/// - 後: 負の数は ERROR_INVALID_PARAMETER で NULL。他は新しい束のハンドル @test(a_batch_takes_what_is_deferred) @test(sake::guests defer::the_default_host_matches_windows)
pub fn begin(view: View<'_>, (count,): (Number,)) -> Result<Answer, Halt> {
    if count.0.cast_signed() < 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let handle = view.batches.begin().ok_or(Halt::Refused(Case::from(User32Case::DeferHandlesExhausted)))?;
    Ok(Answer::new(handle))
}

/// `DeferWindowPos`。
///
/// # Errors
///
/// 開いている束が消えていたとき (内部の不変条件の違反)。
///
/// # 契約
/// - 後: 無いハンドルは ERROR_INVALID_DWP_HANDLE、無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で NULL。他は覚えて同じハンドル @test(a_batch_takes_what_is_deferred) @test(sake::guests defer::the_default_host_matches_windows)
pub fn defer(view: View<'_>, (batch, hwnd, after, x, y, cx, cy, flags): (Number, Hwnd, Hwnd, Coord, Coord, Extent, Extent, Flags)) -> Result<Answer, Halt> {
    if !view.batches.is_open(batch.0) {
        return Ok(Answer::fail(WinError::INVALID_DWP_HANDLE, 0));
    }
    if !view.windows.contains_key(&hwnd) {
        return Ok(Answer::fail(WinError::INVALID_WINDOW_HANDLE, 0));
    }
    let given = [x.0, y.0, cx.0, cy.0].map(i32::cast_unsigned);
    if !view.batches.add(batch.0, Deferred { hwnd, after: after.0, given, flags: flags.0 }) {
        return Err(Halt::Broken(Broken::State("覚える束が無い")));
    }
    Ok(Answer::new(batch.0))
}
