//! `SetCursorPos` と、`GetCursorInfo` の借りる状態 (処理は `sake_user32_core::cursorcalls`)。

use sake::end::End;
use sake::win::api::TRUE;
use sake::win::args::Coord;
use sake::win::ctx::Ctx;
use crate::User;
use sake_geom::Point;
use sake_user32_core::cursorcalls::{Info, Shown};
use sake::win::Reply;

/// # 契約
/// - 拒む: [`super::late::place`] の拒むもの
/// - 後: カーソルを動かし、下にウィンドウがあれば (位置が変わらなくても) 後で WM_MOUSEMOVE を積むことにして ([`super::late`])、TRUE を返す @test(sake::guests rawmsg::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Coord, Coord)) -> Result<Reply, End>)]
pub(crate) fn set_cursor_pos(ctx: &mut Ctx<'_, '_, User>, (x, y): (Coord, Coord)) -> Result<Reply, End> {
    let (x, y) = (x.0, y.0);
    let (user, _, env) = ctx.parts();
    super::late::place(user, env, Point { x, y })?;
    Ok(Reply::Return(TRUE))
}

/// `GetCursorInfo` の借りる状態。
pub(crate) fn info<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Info<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    let user: &User = user;
    let at = user.desktop.cursor;
    let under = user.window_at(at).and_then(|hwnd| user.window(hwnd.0)).map(|window| Shown { count: user.cursors.count(window.thread), current: user.cursors.of(window.thread).map(|cursor| cursor.0) });
    Info { at, under, guest: sake::win::step::Guest::new(env, process) }
}
