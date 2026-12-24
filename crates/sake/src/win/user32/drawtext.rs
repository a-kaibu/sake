//! 一行の文字の大きさを測る DrawTextA (DT_CALCRECT)。
//!
//! Windows 実機 (guest/drawtext.golden、808) で測った決まり (体験版 b502 の Delphi の TCustomLabel が呼ぶ形):
//! DT_CALCRECT | DT_EXPANDTABS で、制御文字も `&` も無い一行の文字を渡すと、長方形の左上は変えず、右を GetTextExtentPoint32A の
//! 幅だけ左から、下を tmHeight だけ上から離した所にして、tmHeight を返す。長さ -1 は終わりの 0 まで。最後のエラーは毎回 0 になる。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::args::{DataLength, Flags, Hdc};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::codepage::{Length, read_bytes};
use crate::win::user32::User;
use super::rects::{read_rect_at, write_rect_at};

/// 文字の大きさを測る関数。
pub static APIS: [Api; 1] = [
    api!(User32, "DrawTextA", typed draw_text_a),
];

/// 測った形: DT_CALCRECT | DT_EXPANDTABS。
const MEASURE: u32 = 0x0440;
/// 終わりの 0 まで測る長さ。
const TERMINATED: u32 = u32::MAX;

/// DT_CALCRECT が書く長方形: 左上 (`left`, `top`) から文字の大きさ (`width`, `height`) だけ離した右下。
///
/// # 契約
/// - 後: 左上はそのままで、右は左に幅を、下は上に高さを足した所 (32 ビットで回る) @test(sake::guests drawtext::the_default_host_matches_windows) @kani(user_measured_text_rect)
///
/// 篩型で絞らない: 座標はどの値でも (足すだけ)
#[must_use]
pub(super) const fn measured(left: i32, top: i32, (width, height): (i32, i32)) -> [i32; 4] {
    [left, top, left.wrapping_add(width), top.wrapping_add(height)]
}

/// 折り返しも前置きの文字も解かずに測れる一行の文字か。
///
/// # 契約
/// - 後: 空でなく、制御文字 (0x00 から 0x1F と 0x7F) も `&` も含まなければ真 @test(sake::guests drawtext::the_default_host_matches_windows) @kani(user_measured_text_plain)
///
/// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
#[must_use]
pub(super) fn plain(text: &[u8]) -> bool {
    !text.is_empty() && text.iter().all(|byte| !byte.is_ascii_control() && *byte != b'&')
}

/// # 契約
/// - 拒む: DT_CALCRECT | DT_EXPANDTABS の他の形、-1 の他の負の長さ、[`plain`] でない文字、読めない文字、[`super::needs::text_extent`] の拒むもの、読めないか書けない長方形なら `End`
/// - 後: 長方形を [`measured`] にして tmHeight を返し、最後のエラーを 0 にする @test(sake::guests drawtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 長方形を書いた後で最後のエラーを書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hdc, Va, DataLength, Va, Flags)) -> Result<Reply, End>)]
fn draw_text_a(ctx: &mut Ctx<'_, '_, User>, (dc, text, count, rect, format): (Hdc, Va, DataLength, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "DrawTextA";
    if format.0 != MEASURE {
        return Err(unsupported(API, User32Case::DrawTextForm));
    }
    let length = match count.0 {
        TERMINATED => Length::Terminated,
        count if count.cast_signed() < 0 => return Err(unsupported(API, User32Case::DrawTextForm)),
        count => Length::Counted(count),
    };
    let Some(mut bytes) = read_bytes(ctx.process(), ctx.env(), text.get(), length)? else {
        return Err(unsupported(API, User32Case::UnreadableWritableMemory));
    };
    if count.0 == TERMINATED {
        bytes.pop();
    }
    if !plain(&bytes) {
        return Err(unsupported(API, User32Case::DrawTextLayout));
    }
    let [left, top, _, _] = read_rect_at(ctx, API, rect.get())?;
    let size = super::needs::text_extent(ctx, API, dc.0, &bytes)?;
    write_rect_at(ctx, API, rect.get(), measured(left, top, size))?;
    ctx.set_last_error(WinError::SUCCESS)?;
    let (_, height) = size;
    Ok(Reply::Return(height.cast_unsigned()))
}

#[cfg(kani)]
mod proofs;
