//! システムのアイコンとカーソル: LoadIconA・LoadCursorA・DestroyIcon と、システムのカーソルの DestroyCursor。
//!
//! 全て Windows 実機 (guest/icons.golden) で測った。モジュールが NULL のときの番号ごとの結果の表は build.rs が
//! guest/icons.golden から作る (`LOADED_ICONS`・`LOADED_CURSORS`)。在る番号は番号ごとに別の共有のハンドルを返し、
//! 何度呼んでも同じハンドル、DestroyIcon・DestroyCursor は TRUE を返しても消えない。始めの今のカーソル
//! ([`ARROW`]) は IDC_ARROW の共有のハンドルとは違う。資源のディレクトリの無いモジュールは NULL と
//! ERROR_RESOURCE_DATA_NOT_FOUND。

use sake_winapi::args::{Ansi, Wide};
use sake_num::{Absent, OrAbsent};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use crate::User;
use super::cursor::{ARROW, Hcursor};
use sake_user32_core::cursors::icons::{self, Iconing, SharedHandles};
pub(super) use sake_user32_core::cursors::icons::{Copied, Standing};
use sake_user32_core::iconload::{self, Icons, Kind, Load, Loaded, Loading, Pointers, Tables};
use sake::win::api::Api;
use sake::win::error::WinError;

/// アイコンの関数。
pub static APIS: [Api; 7] = [
    row!(User32, "LoadIconA", narrow step(loading) Load<Icons<Ansi>>, crate::frame::FirstUse::BOTH),
    row!(User32, "LoadIconW", step(loading) Load<Icons<Wide>>, crate::frame::FirstUse::BOTH),
    row!(User32, "LoadCursorA", narrow step(loading) Load<Pointers<Ansi>>, crate::frame::FirstUse::BOTH),
    row!(User32, "LoadCursorW", step(loading) Load<Pointers<Wide>>, crate::frame::FirstUse::BOTH),
    row!(User32, "CreateIcon", pure(crate::cursor::creating) icons::create_icon, crate::frame::FirstUse::CALLED),
    row!(User32, "DestroyIcon", pure(iconing) icons::destroy_icon, crate::frame::FirstUse::CALLED),
    row!(User32, "CopyIcon", pure(iconing) icons::copy_icon, crate::frame::FirstUse::CALLED),
];

include!(concat!(env!("OUT_DIR"), "/icons_table.rs"));

/// システムの番号ごとの結果の表。
const TABLES: Tables = Tables { icons: &LOADED_ICONS, cursors: &LOADED_CURSORS };

/// システムのカーソル LoadCursorA(NULL, `id`) の共有のハンドル (無い番号なら 0)。
///
/// # 契約
/// - 後: LoadCursorA(NULL, `id`) の返すハンドル @test(sake::guests setcurdef::the_default_host_matches_windows)
pub(super) fn system_cursor(id: u32) -> u32 {
    TABLES.handle_of(Kind::Cursor, id).map(|handle| handle.0).absent(Absent::NotFound, 0)
}

/// LoadIconA(NULL, ..) と LoadCursorA(NULL, ..) の返す共有のハンドルの並び。
///
/// # 契約
/// - 後: アイコンの並びの後にカーソルの並び @test(sake::translated guest::icons::the_translated_run_matches_windows)
pub(super) fn shared_icons_and_cursors() -> SharedHandles {
    TABLES.shared()
}

/// アプリケーションの絵 (LoadIconA(NULL, IDI_APPLICATION)) の共有のハンドル。
///
/// # 契約
/// - 後: 0 でない共有のハンドル @test(sake::guests dxsound::the_default_host_matches_windows)
#[must_use]
pub fn application_icon() -> u32 {
    TABLES.handle_of(Kind::Icon, 32512).map(|handle| handle.0).absent(Absent::NotFound, 0)
}

/// ハンドル `handle` の種類。
///
/// # 契約
/// - 後: [`cursors::standing`](icons::standing) の種類 @test(sake::guests iconown::the_default_host_matches_windows)
pub(super) fn standing(user: &User, handle: Hcursor) -> Standing {
    icons::standing(&user.cursors, &user.caption_icons, shared_icons_and_cursors(), handle)
}

/// 大きいアイコン `source` から小さいアイコンを作るときの最後のエラー。
///
/// # 契約
/// - 拒む: [`icons::copied`] の拒むもの
/// - 後: [`icons::copied`] の結果 @test(sake::guests iconown::the_default_host_matches_windows)
pub(super) fn copied(user: &User, source: Hcursor) -> Result<Copied, User32Case> {
    icons::copied(standing(user, source), user.cursors.picture(source))
}

/// ハンドル `handle` がどの種類でもないか。
///
/// # 契約
/// - 後: [`standing`] が [`Standing::Nothing`] なら真 @test(sake::guests iconclass::the_default_host_matches_windows)
#[flux_rs::spec(fn(&User, Hcursor) -> bool)]
pub(super) fn is_nothing(user: &User, handle: Hcursor) -> bool {
    standing(user, handle) == Standing::Nothing
}

/// DestroyIcon と CopyIcon の借りる状態。
fn iconing<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Iconing<'a> {
    let user = ctx.dll_mut();
    Iconing { cursors: &mut user.cursors, classes: &user.local.classes, made: &user.caption_icons, shared: shared_icons_and_cursors() }
}

/// 始めの今のカーソルは共有のハンドルと重ならない。
const _: () = assert!(ARROW.0 < iconload::FIRST_SHARED);

/// LoadIcon・LoadCursor・LoadImage の借りる状態。
pub(super) fn loading<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Loading<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    Loading { cursors: &mut user.cursors, tables: TABLES, guest: Guest::new(env, process) }
}
