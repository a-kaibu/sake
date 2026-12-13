//! システムのアイコンとカーソル: LoadIconA・LoadCursorA・DestroyIcon と、システムのカーソルの DestroyCursor。
//!
//! 全て Windows 実機 (guest/icons.golden) で測った。モジュールが NULL のときの番号ごとの結果の表は build.rs が
//! guest/icons.golden から作る (`LOADED_ICONS`・`LOADED_CURSORS`)。在る番号は番号ごとに別の共有のハンドルを返し、
//! 何度呼んでも同じハンドル、DestroyIcon・DestroyCursor は TRUE を返しても消えない。始めの今のカーソル
//! ([`ARROW`]) は IDC_ARROW の共有のハンドルとは違う。資源のディレクトリの無いモジュールは NULL と
//! ERROR_RESOURCE_DATA_NOT_FOUND。

use super::cursor::{ARROW, Hcursor};
use crate::end::End;
use crate::win::api::{Api, At, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows};

/// アイコンの関数。
pub static APIS: [Api; 3] = [
    api!("user32", "LoadIconA", load_icon_a, 2),
    api!("user32", "LoadCursorA", load_cursor_a, 2),
    api!("user32", "DestroyIcon", destroy_icon, 1),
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
    /// - 前: なし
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
/// - 前: なし
/// - 後: (種類、番号) の並び @test(the_icons_scenario_translated_matches_windows)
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
/// - 前: なし
/// - 拒む: 共有のハンドルの無い番号なら `None`
/// - 後: 並びの位置から決まる奇数のハンドル @test(the_icons_scenario_translated_matches_windows)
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
/// - 前: なし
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
/// - 前: なし
/// - 後: LoadCursorA(NULL, ..) の返す共有のハンドルなら真 @test(the_icons_scenario_translated_matches_windows)
#[must_use]
pub fn is_shared_cursor(handle: Hcursor) -> bool {
    shared_kind(handle) == Some(Kind::Cursor)
}

/// 共有のアイコン (LoadIconA(NULL, ..) のハンドル) の番号。
///
/// # 契約
/// - 前: なし
/// - 拒む: 共有のアイコンでなければ `None`
/// - 後: そのハンドルを返す LoadIconA(NULL, 番号) の番号 @test(sake::iconerr iconerr::the_default_host_matches_windows)
#[must_use]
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
/// - 前: なし
/// - 拒む: 番号でない名前、測っていない番号、モジュールでないハンドル、[`super::rescursor::load`]・[`super::rescursor::load_icon`] の拒むものなら `End`
/// - 後: モジュールが NULL なら測った表の結果 (共有のハンドル、NULL、NULL と最後のエラー)。資源のディレクトリの無いモジュールは NULL と ERROR_RESOURCE_DATA_NOT_FOUND。あるモジュールは資源のカーソル (guest/rescursor.golden) @test(the_icons_scenario_translated_matches_windows) @test(the_rescursor_scenario_translated_matches_windows)
/// - 変える: env, win.user
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn load(win: &mut Windows, env: &mut Env<'_>, at: At, kind: Kind, module: u32, name: u32) -> Result<Reply, End> {
    if module != 0 {
        let Some(resources) = win.resources_of(module) else {
            // 実機は実行ファイルでもゲストの DLL でもないハンドルを ERROR_RESOURCE_DATA_NOT_FOUND で 0 とする (membad プローブの ldcur.mod_one は 0x714)。
            return win.fail(env, at.thread, WinError::RESOURCE_DATA_NOT_FOUND, 0);
        };
        return match (resources.is_some(), kind) {
            (false, Kind::Icon | Kind::Cursor) => win.fail(env, at.thread, WinError::RESOURCE_DATA_NOT_FOUND, 0),
            (true, Kind::Cursor) => super::rescursor::load(win, env, at, module, name),
            (true, Kind::Icon) => super::rescursor::load_icon(win, env, at, module, name),
        };
    }
    let name = if name > u32::from(u16::MAX) {
        // 実機: 文字列の名前は # の後が十進の数ならその番号のカーソル/アイコンを読む
        // (membad プローブの cursor.hash_arrow — "#32512" は矢印の共有のハンドル)。
        // 他の文字列は graceful に ERROR_RESOURCE_NAME_NOT_FOUND で 0 (cursor.hash_bad/hash_empty)。
        let text = match super::api::name(win, env, at, kind.api(), name)? {
            Ok(Ok(text)) => text,
            Ok(Err(id)) => return Ok(Reply::Return(u32::from(id))),
            Err(reply) => return Ok(reply),
        };
        let Some(digits) = text.strip_prefix(b"#") else {
            return win.fail(env, at.thread, WinError::RESOURCE_NAME_NOT_FOUND, 0);
        };
        let mut value: u32 = 0;
        let mut numeric = !digits.is_empty();
        for &digit in digits {
            if !digit.is_ascii_digit() {
                numeric = false;
                break;
            }
            value = value.saturating_mul(10).saturating_add(u32::from(digit.wrapping_sub(b'0')));
        }
        if !numeric {
            return win.fail(env, at.thread, WinError::RESOURCE_NAME_NOT_FOUND, 0);
        }
        value
    } else {
        name
    };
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
        None => Err(unsupported(kind.api(), "測っていない番号")),
        Some(Loaded::Null) => Ok(Reply::Return(0)),
        Some(Loaded::Missing(error)) => win.fail(env, at.thread, error, 0),
        Some(Loaded::Shared) => Ok(Reply::Return(handle_of(kind, name).map_or(0, |handle| handle.0))),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: `load` が拒むものなら `End`
/// - 後: `load` のアイコン @test(the_icons_scenario_translated_matches_windows)
/// - 変える: env, win.user
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn load_icon_a(win: &mut Windows, env: &mut Env<'_>, at: At, [module, name]: [u32; 2]) -> Result<Reply, End> {
    load(win, env, at, Kind::Icon, module, name)
}

/// # 契約
/// - 前: なし
/// - 拒む: `load` が拒むものなら `End`
/// - 後: `load` のカーソル @test(the_icons_scenario_translated_matches_windows)
/// - 変える: env, win.user
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn load_cursor_a(win: &mut Windows, env: &mut Env<'_>, at: At, [module, name]: [u32; 2]) -> Result<Reply, End> {
    load(win, env, at, Kind::Cursor, module, name)
}

/// # 契約
/// - 前: なし
/// - 拒む: 共有のアイコンと NULL の他のハンドルなら `End`
/// - 後: 共有のアイコン (システムと資源の) は消さずに TRUE (最後のエラーは変えない)。NULL は FALSE と ERROR_INVALID_CURSOR_HANDLE @test(the_icons_scenario_translated_matches_windows) @test(the_resicon_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn destroy_icon(win: &mut Windows, env: &mut Env<'_>, at: At, [icon]: [u32; 1]) -> Result<Reply, End> {
    if icon == 0 {
        return win.fail(env, at.thread, WinError::INVALID_CURSOR_HANDLE, FALSE);
    }
    if shared_kind(Hcursor(icon)) == Some(Kind::Icon) || super::rescursor::is_loaded_icon(win, Hcursor(icon)) {
        return Ok(Reply::Return(TRUE));
    }
    Err(unsupported("DestroyIcon", "共有のアイコンでないハンドル"))
}

/// 始めの今のカーソルは共有のハンドルと重ならない。
const _: () = assert!(ARROW.0 < FIRST_SHARED);
