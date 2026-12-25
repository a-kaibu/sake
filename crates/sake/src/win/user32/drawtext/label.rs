//! ラベルの名前の大きさを測る DrawTextA (体験版 b502 の Delphi の TCustomLabel。旗は DT_CALCRECT | DT_EXPANDTABS)。
//!
//! Windows 実機 (guest/drawtext.golden、808) で測った決まり: 制御文字も `&` も無い一行の文字を渡すと、長方形の左上は変えず、右を
//! GetTextExtentPoint32A の幅だけ左から、下を tmHeight だけ上から離した所にして、tmHeight を返す。文字はコードページではなくフォントの
//! 文字集合で読む。長さ -1 は終わりの 0 まで。最後のエラーは毎回 0 になる。

use super::super::{Rect, User, needs};
use super::caption::{API, read};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{read_rect_16, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

/// DT_CALCRECT | DT_EXPANDTABS。
pub(super) const FLAGS: u32 = 0x440;

/// DT_CALCRECT が書く長方形: 左上 (`left`, `top`) から文字の大きさ (`width`, `height`) だけ離した右下。
///
/// # 契約
/// - 後: 左上はそのままで、右は左に幅を、下は上に高さを足した所 (32 ビットで回る) @test(sake::guests drawtext::the_default_host_matches_windows) @kani(user_measured_text_rect)
///
/// 篩型で絞らない: 座標はどの値でも (足すだけ)
#[must_use]
#[flux_rs::spec(fn(i32, i32, (i32, i32)) -> [i32; 4])]
const fn measured(left: i32, top: i32, (width, height): (i32, i32)) -> [i32; 4] {
    [left, top, left.wrapping_add(width), top.wrapping_add(height)]
}

/// 折り返しも前置きの文字も解かずに測れる一行の文字か。
///
/// # 契約
/// - 後: 空でなく、制御文字 (0x00 から 0x1F と 0x7F) も `&` も含まなければ真 @test(sake::guests drawtext::the_default_host_matches_windows) @kani(user_measured_text_plain)
///
/// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(&[u8]) -> bool)]
fn plain(text: &[u8]) -> bool {
    !text.is_empty() && text.iter().all(|byte| !byte.is_ascii_control() && *byte != b'&')
}

/// 旗 [`FLAGS`] の DrawTextA。
///
/// # 契約
/// - 拒む: [`plain`] でない文字 (Windows で測っていない)、[`read`] と [`needs::text_extent`] の拒むもの、読めないか書けない長方形
/// - 後: 長方形を [`measured`] にして tmHeight を返し、最後のエラーを 0 にする @test(sake::guests drawtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 長方形を書いた後で最後のエラーを書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn measure(ctx: &mut Ctx<'_, '_, User>, (dc, text, count, rect): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let bytes = read(ctx, text, count)?;
    if !plain(&bytes) {
        return Err(unsupported(API, User32Case::UnmeasuredDrawTextFlags));
    }
    let at = ctx.at();
    let Ok([left, top, _, _]) = read_rect_16(ctx.core().process, ctx.env(), at, rect)? else { return Err(unsupported(API, User32Case::UnreadableRect)) };
    let size = needs::text_extent(ctx, API, dc, &bytes)?;
    let [left, top, right, bottom] = measured(left, top, size);
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(rect), &Rect { left, top, right, bottom }.bytes()).or_unsupported(API, User32Case::UnwritableRect)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    let (_, height) = size;
    Ok(Reply::Return(height.cast_unsigned()))
}

#[cfg(kani)]
mod proofs;
