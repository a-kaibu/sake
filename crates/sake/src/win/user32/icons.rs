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
use super::cursor::{ARROW, Hcursor, Mono};
use crate::end::End;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::Reply;

/// アイコンの関数。
pub static APIS: [Api; 4] = [
    api!(User32, "LoadIconA", load_icon_a, crate::win::api::FirstUse::BOTH),
    api!(User32, "LoadCursorA", load_cursor_a, crate::win::api::FirstUse::BOTH),
    api!(User32, "CreateIcon", create_icon, crate::win::api::FirstUse::CALLED),
    api!(User32, "DestroyIcon", destroy_icon, crate::win::api::FirstUse::CALLED),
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
    /// LoadIconA。
    Icon,
    /// LoadCursorA。
    Cursor,
}

impl Kind {
    /// 関数の名前。
    ///
    /// # 契約
    /// - 後: LoadIconA か LoadCursorA @test(the_icons_scenario_translated_matches_windows)
    const fn api(self) -> &'static str {
        match self {
            Kind::Icon => "LoadIconA",
            Kind::Cursor => "LoadCursorA",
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

/// 共有のカーソル (LoadCursorA(NULL, ..) のハンドル) か。
///
/// # 契約
/// - 後: LoadCursorA(NULL, ..) の返す共有のハンドルなら真 @test(the_icons_scenario_translated_matches_windows)
#[must_use]
pub fn is_shared_cursor(handle: Hcursor) -> bool {
    shared_kind(handle) == Some(Kind::Cursor)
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

/// LoadIconA・LoadCursorA。
///
/// # 契約
/// - 拒む: 番号でない名前、測っていない番号、モジュールでないハンドル、[`super::rescursor::load`]・[`super::rescursor::load_icon`] の拒むものなら `End`
/// - 後: モジュールが NULL なら測った表の結果 (共有のハンドル、NULL、NULL と最後のエラー)。資源のディレクトリの無いモジュールは NULL と ERROR_RESOURCE_DATA_NOT_FOUND。あるモジュールは資源のカーソル (guest/rescursor.golden) @test(the_icons_scenario_translated_matches_windows) @test(the_rescursor_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Kind, u32, u32) -> Result<Reply, End>)]
fn load(ctx: &mut Ctx<'_, '_, User>, kind: Kind, module: u32, name: u32) -> Result<Reply, End> {
    if module != 0 {
        let resources = ctx.core().resources_of(module).or(Err(unsupported(kind.api(), User32Case::NotImageHandle)))?;
        return match (resources.is_some(), kind) {
            (false, Kind::Icon | Kind::Cursor) => ctx.fail(WinError::RESOURCE_DATA_NOT_FOUND, 0),
            (true, Kind::Cursor) => super::rescursor::load(ctx, module, name),
            (true, Kind::Icon) => super::rescursor::load_icon(ctx, module, name),
        };
    }
    if name > u32::from(u16::MAX) {
        return Err(unsupported(kind.api(), User32Case::NameNotNumber));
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
        None => Err(unsupported(kind.api(), User32Case::UnmeasuredIndex)),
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
    load(ctx, Kind::Icon, module, name)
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
    load(ctx, Kind::Cursor, module, name)
}

/// ハンドルの今の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Standing {
    /// LoadIconA(NULL, ..) の標準の共有のアイコン。
    Stock,
    /// LoadIconA が資源から作った共有のアイコン。
    Loaded,
    /// CreateIcon のアイコン。
    Created,
    /// WM_SETICON が大きいアイコンから作った小さいアイコン。
    Made,
    /// カーソル。
    Cursor,
    /// どれでもない (壊したアイコンも)。
    Nothing,
}

/// ハンドル `handle` の種類。
///
/// # 契約
/// - 拒む: なし
/// - 後: ハンドルを振った関数の種類。どの表にも無ければ [`Standing::Nothing`] @test(sake::guests iconown::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hcursor) -> Standing)]
fn standing(user: &User, handle: Hcursor) -> Standing {
    let cursors = &user.cursors;
    match shared_kind(handle) {
        Some(Kind::Icon) => return Standing::Stock,
        Some(Kind::Cursor) => return Standing::Cursor,
        None => {}
    }
    if super::rescursor::is_loaded_icon(user, handle) {
        Standing::Loaded
    } else if cursors.created.contains_key(&handle) {
        Standing::Created
    } else if cursors.is_made(handle) {
        Standing::Made
    } else if handle == ARROW || cursors.is_created_cursor(handle) {
        Standing::Cursor
    } else {
        Standing::Nothing
    }
}

/// 大きいアイコン `source` から小さいアイコンを作るときの最後のエラー (Windows 実機 guest/iconown.golden・seticon.golden)。
///
/// # 契約
/// - 拒む: アイコンでない (壊したアイコンも) なら `None` (作れず、最後のエラーは変えない)
/// - 後: 標準のアイコンは ERROR_INVALID_HANDLE、資源のアイコンは 0、CreateIcon のアイコンは変えない @test(sake::guests iconown::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hcursor) -> Option<Option<WinError>>)]
pub(super) fn copied(user: &User, source: Hcursor) -> Option<Option<WinError>> {
    match standing(user, source) {
        Standing::Stock => Some(Some(WinError::INVALID_HANDLE)),
        Standing::Loaded => Some(Some(WinError::SUCCESS)),
        Standing::Created => Some(None),
        Standing::Made | Standing::Cursor | Standing::Nothing => None,
    }
}

/// CreateIcon の大きさの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sized {
    /// この幅と高さで作る。
    Make(u32, u32),
    /// NULL (在ればその最後のエラー)。
    Fail(Option<WinError>),
}

/// CreateIcon の幅と高さで作れるか (Windows 実機 guest/iconown.golden)。
///
/// # 契約
/// - 拒む: 負の高さ (Windows で測っていない) なら `None`
/// - 後: 0 の幅か高さは ERROR_INVALID_PARAMETER の NULL、負の幅は最後のエラーを変えずに NULL、他はその大きさ @kani(user_icon_sized)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[flux_rs::spec(fn(i32, i32) -> Option<Sized>)]
const fn sized(width: i32, height: i32) -> Option<Sized> {
    if height < 0 {
        return None;
    }
    Some(if width == 0 || height == 0 {
        Sized::Fail(Some(WinError::INVALID_PARAMETER))
    } else if width < 0 {
        Sized::Fail(None)
    } else {
        Sized::Make(width.cast_unsigned(), height.cast_unsigned())
    })
}

/// # 契約
/// - 拒む: 白黒 (面が 1、画素が 1 ビット) の他の形、負の高さ ([`sized`])、ハンドルが尽きたなら `End`
/// - 後: AND と XOR の面を読んでアイコンを作り、ハンドルを返す (最後のエラーは変えない)。大きさが悪ければ [`sized`] の NULL。面を読めなければ access violation @test(sake::guests iconown::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_icon(ctx: &mut Ctx<'_, '_, User>, (_instance, width, height, planes, bits, and, xor): (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateIcon";
    let (width, height) = match sized(width.cast_signed(), height.cast_signed()).ok_or(unsupported(API, User32Case::NegativeIconHeight))? {
        Sized::Make(width, height) => (width, height),
        Sized::Fail(Some(error)) => return ctx.fail(error, 0),
        Sized::Fail(None) => return Ok(Reply::Return(0)),
    };
    if (planes & 0xFF, bits & 0xFF) != (1, 1) {
        return Err(unsupported(API, User32Case::ColorIcon));
    }
    let planes = match super::cursor::read_planes(ctx, (width, height), [and, xor])? {
        Ok(planes) => planes,
        Err(reply) => return Ok(reply),
    };
    let handle = ctx.dll_mut().cursors.create_icon(Mono { size: (width, height), planes }).ok_or(unsupported(API, User32Case::CursorHandlesExhausted))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 拒む: カーソルと、大きいアイコンから作った小さいアイコンのハンドルなら `End`
/// - 後: 共有のアイコン (システムと資源の) は消さずに TRUE、CreateIcon のアイコンは消して TRUE (どちらも最後のエラーは変えない)。NULL とハンドルでない値は FALSE と ERROR_INVALID_CURSOR_HANDLE @test(sake::guests iconown::the_default_host_matches_windows) @test(the_icons_scenario_translated_matches_windows) @test(the_resicon_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn destroy_icon(ctx: &mut Ctx<'_, '_, User>, (icon,): (u32,)) -> Result<Reply, End> {
    let handle = Hcursor(icon);
    match standing(ctx.dll(), handle) {
        Standing::Stock | Standing::Loaded => Ok(Reply::Return(TRUE)),
        Standing::Created => {
            ctx.dll_mut().cursors.created.remove(&handle);
            Ok(Reply::Return(TRUE))
        }
        Standing::Nothing => ctx.fail(WinError::INVALID_CURSOR_HANDLE, FALSE),
        Standing::Made | Standing::Cursor => Err(unsupported("DestroyIcon", User32Case::NotSharedIcon)),
    }
}

/// 始めの今のカーソルは共有のハンドルと重ならない。
const _: () = assert!(ARROW.0 < FIRST_SHARED);
