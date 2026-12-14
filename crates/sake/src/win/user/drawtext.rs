//! テキストを矩形に描く関数 (user32 の `DrawTextA` — membad プローブの drawtext 系列)。
//!
//! 実機の測定: NULL の文字列はエラーを変えず 0、矩形は NULL でも読みにいって潰れる。
//! 空でない一行の返り値は既定のフォントの高さ 18。グリフの描画と選択肢の整形は
//! まだ測っていない (台帳)。

use crate::end::End;
use crate::win::api::{Api, At, api, read_rect_16, unsupported};
use crate::win::{Env, Reply, Windows};

/// テキストを矩形に描く関数。
pub static APIS: [Api; 1] = [
    api!("user32", "DrawTextA", draw_text_a, 5),
];

/// # 契約
/// - 前: なし
/// - 拒む: 0 でない整形の選択肢なら `Unsupported`
/// - 後: 矩形を読み (読めなければアクセス違反)、NULL の文字列か長さ 0 はエラーを変えず 0。空でない一行は既定のフォントの高さ 18 を返す
/// - 変える: env
/// - 失敗: 変えうる env — 矩形を読むために借りる
fn draw_text_a(win: &mut Windows, env: &mut Env<'_>, at: At, [_dc, text, count, rect, format]: [u32; 5]) -> Result<Reply, End> {
    const API: &str = "DrawTextA";
    // 実機 (membad プローブの drawtext.rect_null): 矩形は文字列を確かめる前に読みにいく — NULL は自然な例外。
    if let Err(reply) = read_rect_16(win, env, at, rect)? {
        return Ok(reply);
    }
    // 実機 (drawtext.in_null): NULL の文字列はエラーを変えず 0。
    if text == 0 || count == 0 {
        return Ok(Reply::Return(0));
    }
    if format != 0 {
        return Err(unsupported(API, "整形の選択肢"));
    }
    // 実機 (drawtext.rect_ro・guest/drawtext.golden): 空でない一行は既定のフォントの高さ 18 を返し、
    // 最後のエラーを 0 にする。グリフの描画はフォントの深井戸 — 測定は返り値だけなので描かずに高さを返す。
    win.set_last_error(env, at.thread, crate::win::error::WinError(0))?;
    Ok(Reply::Return(18))
}
