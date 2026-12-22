//! システムのアイコンとカーソル: LoadIconA・LoadCursorA・DestroyIcon と、システムのカーソルの DestroyCursor。
//!
//! 全て Windows 実機 (guest/icons.golden) で測った。モジュールが NULL のときの番号ごとの結果の表は build.rs が
//! guest/icons.golden から作る (`LOADED_ICONS`・`LOADED_CURSORS`)。在る番号は番号ごとに別の共有のハンドルを返し、
//! 何度呼んでも同じハンドル、DestroyIcon・DestroyCursor は TRUE を返しても消えない。始めの今のカーソル
//! ([`ARROW`]) は IDC_ARROW の共有のハンドルとは違う。資源のディレクトリの無いモジュールは NULL と
//! ERROR_RESOURCE_DATA_NOT_FOUND。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use super::Encoding;
use super::cursor::{ARROW, Hcursor};
use crate::end::End;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::Reply;

/// アイコンの関数。
pub static APIS: [Api; 5] = [
    api!(User32, "LoadIconA", load_icon_a, crate::win::api::FirstUse::BOTH),
    api!(User32, "LoadIconW", load_icon_w, crate::win::api::FirstUse::CALLED),
    api!(User32, "LoadCursorA", load_cursor_a, crate::win::api::FirstUse::BOTH),
    api!(User32, "LoadCursorW", load_cursor_w, crate::win::api::FirstUse::CALLED),
    api!(User32, "DestroyIcon", destroy_icon),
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
    /// - 後: 種類と文字種の関数の名前 @test(the_icons_scenario_translated_matches_windows) @test(sake::guests loadiconw::the_default_host_matches_windows)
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
/// - 後: (種類、番号) の並び @test(the_icons_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn() -> Vec<(Kind, u32)>)]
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
/// - 後: 並びの位置から決まる奇数のハンドル @test(the_icons_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Kind, u32) -> Option<Hcursor>)]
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
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> u32)]
pub(super) fn system_cursor(id: u32) -> u32 {
    handle_of(Kind::Cursor, id).map_or(0, |handle| handle.0)
}

/// 共有のハンドルの種類。
///
/// # 契約
/// - 拒む: 共有のハンドルでなければ `None`
/// - 後: そのハンドルを返す種類 @test(the_icons_scenario_translated_matches_windows)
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
/// - 後: LoadIconA(NULL, ..) か LoadCursorA(NULL, ..) の返す共有のハンドルなら真 @test(super::iconinfo::tests::undrawn_pictures_are_refused)
#[must_use]
pub(super) fn is_shared(handle: Hcursor) -> bool {
    shared_kind(handle).is_some()
}

/// 共有のカーソル (LoadCursorA(NULL, ..) のハンドル) か。
///
/// # 契約
/// - 後: LoadCursorA(NULL, ..) の返す共有のハンドルなら真 @test(the_icons_scenario_translated_matches_windows)
#[must_use]
pub fn is_shared_cursor(handle: Hcursor) -> bool {
    shared_kind(handle) == Some(Kind::Cursor)
}

/// アプリケーションの絵 (LoadIconA(NULL, IDI_APPLICATION)) の共有のハンドル。
///
/// # 契約
/// - 後: 0 でない共有のハンドル @test(sake::guests dxsound::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルは表の値 (引くだけ)
#[must_use]
#[flux_rs::spec(fn() -> u32)]
pub fn application_icon() -> u32 {
    handle_of(Kind::Icon, 32512).map_or(0, |handle| handle.0)
}

/// 共有のアイコン (LoadIconA(NULL, ..) のハンドル) の番号。
///
/// # 契約
/// - 拒む: 共有のアイコンでなければ `None`
/// - 後: そのハンドルを返す LoadIconA(NULL, 番号) の番号 @test(sake::guests iconerr::the_default_host_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Hcursor) -> Option<u32>)]
pub fn shared_icon(handle: Hcursor) -> Option<u32> {
    let mut next = FIRST_SHARED;
    for (kind, id) in shared_handles() {
        if next == handle.0 {
            return (kind == Kind::Icon).then_some(id);
        }
        next = next.saturating_add(2);
    }
    None
}

/// LoadIconA・LoadIconW・LoadCursorA・LoadCursorW。A 版と W 版は名前の読み方だけが違う (Windows 実機 guest/loadiconw.golden)。
///
/// # 契約
/// - 拒む: 番号でない名前、測っていない番号、モジュールでないハンドル、[`super::rescursor::load`]・[`super::rescursor::load_icon`] の拒むものなら `End`
/// - 後: モジュールが NULL なら測った表の結果 (共有のハンドル、NULL、NULL と最後のエラー)。資源のディレクトリの無いモジュールは NULL と ERROR_RESOURCE_DATA_NOT_FOUND。あるモジュールは資源のカーソル (guest/rescursor.golden) @test(the_icons_scenario_translated_matches_windows) @test(the_rescursor_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, Kind, u32, u32) -> Result<Reply, End>)]
fn load(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, kind: Kind, module: u32, name: u32) -> Result<Reply, End> {
    let api = kind.api(encoding);
    if module != 0 {
        let resources = ctx.core().resources_of(module).or(Err(unsupported(api, User32Case::NotImageHandle)))?;
        return match (resources.is_some(), kind) {
            (false, Kind::Icon | Kind::Cursor) => ctx.fail(WinError::RESOURCE_DATA_NOT_FOUND, 0),
            (true, Kind::Cursor) => super::rescursor::load(ctx, encoding, api, module, name),
            (true, Kind::Icon) => super::rescursor::load_icon(ctx, encoding, api, (module, name), super::cursor::IconSize::Default),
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
        Some(Loaded::Shared) => Ok(Reply::Return(handle_of(kind, name).map_or(0, |handle| handle.0))),
    }
}

/// # 契約
/// - 拒む: `load` が拒むものなら `End`
/// - 後: `load` のアイコン @test(the_icons_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn load_icon_a(ctx: &mut Ctx<'_, '_, User>, (module, name): (u32, u32)) -> Result<Reply, End> {
    load(ctx, Encoding::Ansi, Kind::Icon, module, name)
}

/// # 契約
/// - 拒む: `load` が拒むものなら `End`
/// - 後: `load` のアイコン @test(sake::guests loadiconw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn load_icon_w(ctx: &mut Ctx<'_, '_, User>, (module, name): (u32, u32)) -> Result<Reply, End> {
    load(ctx, Encoding::Wide, Kind::Icon, module, name)
}

/// # 契約
/// - 拒む: `load` が拒むものなら `End`
/// - 後: `load` のカーソル @test(the_icons_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn load_cursor_a(ctx: &mut Ctx<'_, '_, User>, (module, name): (u32, u32)) -> Result<Reply, End> {
    load(ctx, Encoding::Ansi, Kind::Cursor, module, name)
}

/// # 契約
/// - 拒む: `load` が拒むものなら `End`
/// - 後: `load` のカーソル @test(sake::guests loadiconw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn load_cursor_w(ctx: &mut Ctx<'_, '_, User>, (module, name): (u32, u32)) -> Result<Reply, End> {
    load(ctx, Encoding::Wide, Kind::Cursor, module, name)
}

/// # 契約
/// - 拒む: 共有のアイコンと NULL の他のハンドルなら `End`
/// - 後: 共有のアイコン (システムと資源の) は消さずに TRUE (最後のエラーは変えない)。NULL は FALSE と ERROR_INVALID_CURSOR_HANDLE @test(the_icons_scenario_translated_matches_windows) @test(the_resicon_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn destroy_icon(ctx: &mut Ctx<'_, '_, User>, (icon,): (u32,)) -> Result<Reply, End> {
    if icon == 0 {
        return ctx.fail(WinError::INVALID_CURSOR_HANDLE, FALSE);
    }
    if shared_kind(Hcursor(icon)) == Some(Kind::Icon) || super::rescursor::is_loaded_icon(ctx.dll(), Hcursor(icon)) {
        return Ok(Reply::Return(TRUE));
    }
    Err(unsupported("DestroyIcon", User32Case::NotSharedIcon))
}

/// 始めの今のカーソルは共有のハンドルと重ならない。
const _: () = assert!(ARROW.0 < FIRST_SHARED);
