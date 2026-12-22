//! カーソルの位置と囲いの API (SetCursorPos・GetCursorPos・ClipCursor)。

use super::Point;
use crate::end::End;
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::Reply;

/// # 契約
/// - 拒む: アプリのウィンドウの上で位置の変わらない呼び出しなら `End`
/// - 後: 位置が同じで下にウィンドウが無ければ何もしない。他はカーソルを動かし、後で WM_MOUSEMOVE を積むことにして ([`super::late`])、TRUE を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — カーソルを動かす途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::user32) fn set_cursor_pos(ctx: &mut Ctx<'_, '_, User>, (x, y): (u32, u32)) -> Result<Reply, End> {
    let (x, y) = (x.cast_signed(), y.cast_signed());
    if ctx.dll().desktop.cursor == (Point { x, y }) {
        // 下にこのアプリのウィンドウが無ければ、WM_MOUSEMOVE を作るかに関わらず何も届かない。
        if ctx.dll().window_at(Point { x, y }).is_none() {
            return Ok(Reply::Return(TRUE));
        }
        return Err(unsupported("SetCursorPos", User32Case::SetCursorPosSameSpot));
    }
    let (user, _, env) = ctx.parts();
    super::late::place(user, env, x, y)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: カーソルの位置を POINT に書いて TRUE。書けなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::user32) fn get_cursor_pos(ctx: &mut Ctx<'_, '_, User>, (point,): (u32,)) -> Result<Reply, End> {
    let cursor = ctx.dll().desktop.cursor;
    crate::win::user32::frame::write_point(ctx, point, [cursor.x, cursor.y])
}

/// カーソルの囲いを解く ClipCursor (NULL) の答え。
///
/// # 契約
/// - 拒む: 矩形があれば `None`
/// - 後: TRUE @kani(user_clip_release)
///
/// 篩型で絞らない: 番地はどの値でも (分けるだけ)
#[flux_rs::spec(fn(u32) -> Option<u32>)]
const fn unclipped(rect: u32) -> Option<u32> {
    if rect == 0 { Some(TRUE) } else { None }
}

/// ClipCursor: カーソルの動ける範囲。範囲を狭める長方形は受けないので、いつも画面の全体。
///
/// # 契約
/// - 拒む: NULL でない長方形なら `Unsupported`
/// - 後: NULL は範囲を画面の全体にして TRUE。最後のエラーは変えない @test(sake::guests dxutwin::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::user32) fn clip_cursor(_: &mut Ctx<'_, '_, User>, (rect,): (u32,)) -> Result<Reply, End> {
    Ok(Reply::Return(unclipped(rect).ok_or(unsupported("ClipCursor", User32Case::ClipCursorRect))?))
}

#[cfg(kani)]
mod proofs;
