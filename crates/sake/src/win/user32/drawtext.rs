//! テキストを矩形に描く関数 (user32 の `DrawTextA` — membad プローブの drawtext 系列)。
//!
//! 実機の測定: NULL の文字列はエラーを変えず 0、矩形は NULL でも読みにいって潰れる。
//! 空でない一行の返り値は既定のフォントの高さ 18。グリフの描画と選択肢の整形は
//! まだ測っていない (台帳)。

use crate::end::End;
use crate::win::api::{Api, api, read_rect_16, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::Reply;

/// テキストを矩形に描く関数。
pub static APIS: [Api; 1] = [
    api!(User32, "DrawTextA", draw_text_a),
];

/// # 契約
/// - 拒む: 0 でない整形の選択肢なら `End`
/// - 後: 矩形を読み (読めなければアクセス違反)、NULL の文字列か長さ 0 はエラーを変えず 0。空でない一行は既定のフォントの高さ 18 を返し、最後のエラーを 0 にする @test(sake::guests drawtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 矩形を読むために借りるか、最後のエラーを書く途中で止まる
fn draw_text_a(ctx: &mut Ctx<'_, '_, User>, (_dc, text, count, rect, format): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "DrawTextA";
    let at = ctx.at();
    // 実機 (membad プローブの drawtext.rect_null): 矩形は文字列を確かめる前に読みにいく — NULL は自然な例外。
    if let Err(reply) = read_rect_16(ctx.core().process, ctx.env(), at, rect)? {
        return Ok(reply);
    }
    // 実機 (drawtext.in_null): NULL の文字列はエラーを変えず 0。長さ 0 も同じ。
    if text == 0 || count == 0 {
        return Ok(Reply::Return(0));
    }
    if format != 0 {
        return Err(unsupported(API, User32Case::DrawTextFormat));
    }
    // 実機 (drawtext.rect_ro・guest/drawtext.golden): 空でない一行は既定のフォントの高さ 18 を返し、
    // 最後のエラーを 0 にする。グリフの描画はフォントの深井戸 — 測定は返り値だけなので描かずに高さを返す。
    ctx.set_last_error(WinError(0))?;
    Ok(Reply::Return(18))
}
