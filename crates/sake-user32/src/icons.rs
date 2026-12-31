//! システムのアイコンとカーソル: LoadIconA・LoadCursorA・DestroyIcon と、システムのカーソルの DestroyCursor。
//!
//! 全て Windows 実機 (guest/icons.golden) で測った。モジュールが NULL のときの番号ごとの結果の表は build.rs が
//! guest/icons.golden から作る (`LOADED_ICONS`・`LOADED_CURSORS`)。在る番号は番号ごとに別の共有のハンドルを返し、
//! 何度呼んでも同じハンドル、DestroyIcon・DestroyCursor は TRUE を返しても消えない。始めの今のカーソル
//! ([`ARROW`]) は IDC_ARROW の共有のハンドルとは違う。資源のディレクトリの無いモジュールは NULL と
//! ERROR_RESOURCE_DATA_NOT_FOUND。

use sake_num::{Absent, OrAbsent};
use sake::guest::Va;
use sake::win::args::Hinstance;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use super::Encoding;
use super::cursor::{ARROW, Hcursor};
use sake_user32_core::cursors::calls::SharedCursors;
use sake_user32_core::cursors::icons::{self, Iconing, SharedHandles};
pub(super) use sake_user32_core::cursors::icons::{Copied, Standing};
use sake::end::End;
use sake::win::api::{Api, unsupported};
use sake::win::error::WinError;
use sake::win::Reply;

/// アイコンの関数。
pub static APIS: [Api; 7] = [
    row!(User32, "LoadIconA", load_icon_a, crate::frame::FirstUse::BOTH),
    row!(User32, "LoadIconW", portable load_icon_w, crate::frame::FirstUse::BOTH),
    row!(User32, "LoadCursorA", load_cursor_a, crate::frame::FirstUse::BOTH),
    row!(User32, "LoadCursorW", portable load_cursor_w, crate::frame::FirstUse::BOTH),
    row!(User32, "CreateIcon", pure(crate::cursor::creating) icons::create_icon, crate::frame::FirstUse::CALLED),
    row!(User32, "DestroyIcon", pure(iconing) icons::destroy_icon, crate::frame::FirstUse::CALLED),
    row!(User32, "CopyIcon", pure(iconing) icons::copy_icon, crate::frame::FirstUse::CALLED),
];

/// LoadIconA・LoadCursorA(NULL, 番号) の測った結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Loaded {
    /// 番号ごとに別の共有のハンドル (最後のエラーは変えない)。
    Shared,
    /// NULL (最後のエラーは変えない)。
    Null,
    /// NULL とその最後のエラー。
    Missing(WinError),
}

include!(concat!(env!("OUT_DIR"), "/icons_table.rs"));

/// 最初の共有のハンドル (奇数で、[`ARROW`] の後、作ったカーソルの前)。
const FIRST_SHARED: u32 = 0x0001_0005;

/// アイコンかカーソルか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// LoadIconA・LoadIconW。
    Icon,
    /// LoadCursorA・LoadCursorW。
    Cursor,
}

impl Kind {
    /// 関数の名前。
    ///
    /// # 契約
    /// - 後: 種類と文字種の関数の名前 @test(sake::translated guest::icons::the_translated_run_matches_windows) @test(sake::guests loadiconw::the_default_host_matches_windows)
    const fn api(self, encoding: Encoding) -> &'static str {
        match self {
            Kind::Icon => encoding.pick("LoadIconA", "LoadIconW"),
            Kind::Cursor => encoding.pick("LoadCursorA", "LoadCursorW"),
        }
    }
}

/// 共有のハンドルの並び (アイコンの表の在る番号、続いてカーソルの表の在る番号)。
///
/// # 契約
/// - 後: (種類、番号) の並び @test(sake::translated guest::icons::the_translated_run_matches_windows)
fn shared_handles() -> Vec<(Kind, u32)> {
    let mut entries = Vec::new();
    for (kind, table) in [(Kind::Icon, LOADED_ICONS.as_slice()), (Kind::Cursor, LOADED_CURSORS.as_slice())] {
        for (id, loaded) in table {
            if *loaded == Loaded::Shared {
                entries.push((kind, *id));
            }
        }
    }
    entries
}

/// 共有のハンドル。
///
/// # 契約
/// - 拒む: 共有のハンドルの無い番号なら `None`
/// - 後: 並びの位置から決まる奇数のハンドル @test(sake::translated guest::icons::the_translated_run_matches_windows)
fn handle_of(kind: Kind, id: u32) -> Option<Hcursor> {
    let mut handle = FIRST_SHARED;
    for entry in shared_handles() {
        if entry == (kind, id) {
            return Some(Hcursor(handle));
        }
        handle = handle.saturating_add(2);
    }
    None
}

/// システムのカーソル LoadCursorA(NULL, `id`) の共有のハンドル (無い番号なら 0)。
///
/// # 契約
/// - 後: LoadCursorA(NULL, `id`) の返すハンドル @test(sake::guests setcurdef::the_default_host_matches_windows)
pub(super) fn system_cursor(id: u32) -> u32 {
    handle_of(Kind::Cursor, id).map(|handle| handle.0).absent(Absent::NotFound, 0)
}

/// LoadCursorA(NULL, ..) の返す共有のハンドルの並び (アイコンの共有のハンドルの後に続く)。
///
/// # 契約
/// - 後: 共有のカーソルのハンドルの並び @test(sake::translated guest::icons::the_translated_run_matches_windows)
pub(super) fn shared_cursors() -> SharedCursors {
    SharedCursors::after(Hcursor(FIRST_SHARED), shared_handles().into_iter().map(|(kind, _)| kind == Kind::Cursor))
}

/// LoadIconA(NULL, ..) と LoadCursorA(NULL, ..) の返す共有のハンドルの並び。
///
/// # 契約
/// - 後: アイコンの並びの後にカーソルの並び @test(sake::translated guest::icons::the_translated_run_matches_windows)
fn shared_icons_and_cursors() -> SharedHandles {
    let icons = shared_handles().into_iter().filter(|(kind, _)| *kind == Kind::Icon).map(|_| true);
    SharedHandles { icons: SharedCursors::after(Hcursor(FIRST_SHARED), icons), cursors: shared_cursors() }
}

/// 共有のハンドルの種類。
///
/// # 契約
/// - 拒む: 共有のハンドルでなければ `None`
/// - 後: そのハンドルを返す種類 @test(sake::translated guest::icons::the_translated_run_matches_windows)
fn shared_kind(handle: Hcursor) -> Option<Kind> {
    let mut next = FIRST_SHARED;
    for (kind, _) in shared_handles() {
        if next == handle.0 {
            return Some(kind);
        }
        next = next.saturating_add(2);
    }
    None
}

/// システムの共有のアイコンかカーソルか。
///
/// # 契約
/// - 後: LoadIconA(NULL, ..) か LoadCursorA(NULL, ..) の返す共有のハンドルなら真 @test(undrawn_pictures_are_refused)
#[must_use]
pub(super) fn is_shared(handle: Hcursor) -> bool {
    shared_kind(handle).is_some()
}


/// アプリケーションの絵 (LoadIconA(NULL, IDI_APPLICATION)) の共有のハンドル。
///
/// # 契約
/// - 後: 0 でない共有のハンドル @test(sake::guests dxsound::the_default_host_matches_windows)
#[must_use]
pub fn application_icon() -> u32 {
    handle_of(Kind::Icon, 32512).map(|handle| handle.0).absent(Absent::NotFound, 0)
}

/// LoadIconA・LoadIconW・LoadCursorA・LoadCursorW。A 版と W 版は名前の読み方だけが違う (Windows 実機 guest/loadiconw.golden)。
///
/// # 契約
/// - 拒む: 番号でない名前、測っていない番号、モジュールでないハンドル、[`super::rescursor::load`]・[`super::rescursor::load_icon`] の拒むものなら `End`
/// - 後: モジュールが NULL なら測った表の結果 (共有のハンドル、NULL、NULL と最後のエラー)。資源のディレクトリの無いモジュールは NULL と ERROR_RESOURCE_DATA_NOT_FOUND。あるモジュールは資源のカーソル (guest/rescursor.golden) @test(sake::translated guest::icons::the_translated_run_matches_windows) @test(sake::translated guest::rescursor::the_translated_run_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, Kind, u32, u32) -> Result<Reply, End>)]
fn load(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, kind: Kind, module: u32, name: u32) -> Result<Reply, End> {
    let api = kind.api(encoding);
    if module != 0 {
        let resources = ctx.core().resources_of(module).or(Err(unsupported(api, User32Case::NotImageHandle)))?;
        return match (resources.is_some(), kind) {
            (false, Kind::Icon | Kind::Cursor) => ctx.fail(WinError::RESOURCE_DATA_NOT_FOUND, 0),
            (true, Kind::Cursor) => super::rescursor::load(ctx, encoding, api, module, name),
            (true, Kind::Icon) => super::rescursor::load_icon(ctx, encoding, api, (Hinstance(module), Va::new(name)), super::cursor::IconSize::Default),
        };
    }
    if name > u32::from(u16::MAX) {
        return Err(unsupported(api, User32Case::NameNotNumber));
    }
    let table: &[(u32, Loaded)] = match kind {
        Kind::Icon => &LOADED_ICONS,
        Kind::Cursor => &LOADED_CURSORS,
    };
    let mut found = None;
    for (id, loaded) in table {
        if *id == name {
            found = Some(*loaded);
        }
    }
    match found {
        None => Err(unsupported(api, User32Case::UnmeasuredIndex)),
        Some(Loaded::Null) => Ok(Reply::Return(0)),
        Some(Loaded::Missing(error)) => ctx.fail(error, 0),
        Some(Loaded::Shared) => Ok(Reply::Return(handle_of(kind, name).map(|handle| handle.0).absent(Absent::NotFound, 0))),
    }
}

/// # 契約
/// - 拒む: `load` が拒むものなら `End`
/// - 後: `load` のアイコン @test(sake::translated guest::icons::the_translated_run_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va)) -> Result<Reply, End>)]
fn load_icon_a(ctx: &mut Ctx<'_, '_, User>, (module, name): (Hinstance, Va)) -> Result<Reply, End> {
    load(ctx, Encoding::Ansi, Kind::Icon, module.0, name.get())
}

/// # 契約
/// - 拒む: `load` が拒むものなら `End`
/// - 後: `load` のアイコン @test(sake::guests loadiconw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va)) -> Result<Reply, End>)]
fn load_icon_w(ctx: &mut Ctx<'_, '_, User>, (module, name): (Hinstance, Va)) -> Result<Reply, End> {
    load(ctx, Encoding::Wide, Kind::Icon, module.0, name.get())
}

/// # 契約
/// - 拒む: `load` が拒むものなら `End`
/// - 後: `load` のカーソル @test(sake::translated guest::icons::the_translated_run_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va)) -> Result<Reply, End>)]
fn load_cursor_a(ctx: &mut Ctx<'_, '_, User>, (module, name): (Hinstance, Va)) -> Result<Reply, End> {
    load(ctx, Encoding::Ansi, Kind::Cursor, module.0, name.get())
}

/// # 契約
/// - 拒む: `load` が拒むものなら `End`
/// - 後: `load` のカーソル @test(sake::guests loadiconw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va)) -> Result<Reply, End>)]
fn load_cursor_w(ctx: &mut Ctx<'_, '_, User>, (module, name): (Hinstance, Va)) -> Result<Reply, End> {
    load(ctx, Encoding::Wide, Kind::Cursor, module.0, name.get())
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
const _: () = assert!(ARROW.0 < FIRST_SHARED);
