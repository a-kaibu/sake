//! ラベルの名前の大きさを測る DrawTextA (体験版 b502 の Delphi の TCustomLabel。旗は DT_CALCRECT | DT_EXPANDTABS)。
//!
//! Windows 実機 (guest/drawtext.golden、808) で測った決まり: 制御文字も `&` も無い一行の文字を渡すと、長方形の左上は変えず、右を
//! GetTextExtentPoint32A の幅だけ左から、下を tmHeight だけ上から離した所にして、tmHeight を返す。文字はコードページではなくフォントの
//! 文字集合で読む。長さ -1 は終わりの 0 まで。最後のエラーは毎回 0 になる。

use super::super::{User, needs};
use super::caption::{API, read};
use sake_geom::{Point, Size};
use sake_user32_core::insets::wrapped;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{read_rect_16, unsupported};
use crate::cases::User32Case;
use sake::win::kernel32::codepage;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

/// DT_CALCRECT | DT_EXPANDTABS。
pub(super) const FLAGS: u32 = 0x440;

/// 折り返しも前置きの文字も解かずに測れる一行の文字か。
///
/// # 契約
/// - 後: 空でなく、制御文字 (0x00 から 0x1F と 0x7F) も `&` も含まなければ真 @test(sake::guests drawtext::the_default_host_matches_windows) @kani(user_measured_text_plain)
#[must_use]
#[flux_rs::spec(fn(&[u8]) -> bool)]
pub(super) fn plain(text: &[u8]) -> bool {
    !text.is_empty() && text.iter().all(|byte| !byte.is_ascii_control() && *byte != b'&')
}

/// 旗 [`FLAGS`] の DrawTextA。
///
/// # 契約
/// - 拒む: [`read`] と [`needs::text_extent`] の拒むもの、読めないか書けない長方形
/// - 後: 幅に詰めをかけ、長方形を [`wrapped`] にして tmHeight を返し、最後のエラーを 0 にする @test(sake::guests drawtext::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 長方形を書いた後で最後のエラーを書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn measure(ctx: &mut Ctx<'_, '_, User>, (dc, text, count, rect): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let bytes = read(ctx, text, count)?;
    let at = ctx.at();
    let Ok([left, top, _, _]) = read_rect_16(ctx.core().process, ctx.env(), at, rect)? else { return Err(unsupported(API, User32Case::UnreadableRect)) };
    let size = needs::text_extent(ctx, API, dc, &bytes)?;
    let (width, height) = size;
    let units = codepage::wide(&bytes, ctx.core().code_page).ok_or(unsupported(API, User32Case::UnreadableDrawText))?;
    let width = width.saturating_add(super::kerned_by(ctx, API, dc, &units, false)?);
    let found = wrapped(Point { x: left, y: top }, Size { width, height });
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(rect), &found.bytes()).or_unsupported(API, User32Case::UnwritableRect)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(height.cast_unsigned()))
}

#[cfg(kani)]
mod proofs;
