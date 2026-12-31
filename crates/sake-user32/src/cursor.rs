//! カーソルの関数の表の行と借りる状態。表と処理は [`sake_user32_core::cursors`]。カーソルの形は覚えるが、ホストの画面のポインタには映さない。

use sake_user32_core::cursorcalls;
use sake_user32_core::cursors::calls::{self, Choosing, Creating};
use sake_geom::Size;
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::step::{Guest, halted};

use sake::end::End;
use sake::guest::Va;
use sake::win::api::Api;
use sake::win::Reply;

pub use sake_user32_core::cursors::{ARROW, Cursor, Cursors, Hcursor, IconSize, Mono, Picture, Usage, Xor, icon_usage};

/// カーソルの関数。
pub static APIS: [Api; 6] = [
    row!(User32, "CreateCursor", narrow pure(creating) calls::create_cursor, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "ShowCursor", pure(shown) cursorcalls::show_cursor),
    row!(User32, "DestroyCursor", pure(choosing) calls::destroy_cursor),
    row!(User32, "GetCursor", narrow pure(current) cursorcalls::get_cursor, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "SetCursor", pure(choosing) calls::set_cursor, crate::frame::FirstUse::CALLED),
    row!(User32, "PtInRect", narrow pure(crate::input::api::asked::guest) sake_user32_core::inputask::pt_in_rect, crate::frame::FirstUse::UNMEASURED),
];

/// 白黒の AND の面と XOR の面を `at` の番地から読む。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 二つの面。触れられなければ access violation の答え @test(sake::translated guest::cursor::the_translated_run_matches_windows) @test(sake::guests iconown::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 面を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32), [Va; 2]) -> Result<Result<[Vec<u8>; 2], Reply>, End>)]
pub(super) fn read_planes(ctx: &mut Ctx<'_, '_, User>, (width, height): (u32, u32), at_planes: [Va; 2]) -> Result<Result<[Vec<u8>; 2], Reply>, End> {
    let (at, process) = (ctx.at(), ctx.process());
    match calls::planes(&mut Guest::new(ctx.env(), process), Size { width, height }, at_planes) {
        Ok(planes) => Ok(Ok(planes)),
        Err(halt) => halted("CreateIcon", at, halt).map(Err),
    }
}

/// CreateCursor の借りる状態。
fn creating<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Creating<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    Creating { cursors: &mut user.cursors, guest: Guest::new(env, process) }
}

/// DestroyCursor と SetCursor の借りる状態。
fn choosing<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Choosing<'a> {
    let thread = ctx.thread();
    let user = ctx.dll_mut();
    Choosing { cursors: &mut user.cursors, classes: &user.local.classes, shared: super::icons::shared_cursors(), thread }
}

/// ShowCursor の変える、呼んだスレッドの表示の数。
fn shown<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> &'a mut i32 {
    let thread = ctx.at().thread;
    let (user, _, _, _) = ctx.layers();
    user.cursors.shown_mut(thread)
}

/// GetCursor の答える、呼んだスレッドの今のカーソル。
fn current(ctx: &mut Ctx<'_, '_, User>) -> Option<u32> {
    let thread = ctx.at().thread;
    let (user, _, _, _) = ctx.layers();
    user.cursors.of(thread).map(|cursor| cursor.0)
}
