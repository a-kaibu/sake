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
use super::cursor::{ARROW, Hcursor};
use crate::end::End;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::Reply;

/// アイコンの関数。
pub static APIS: [Api; 3] = [
    api!(User32, "LoadIconA", load_icon_a, crate::win::api::FirstUse::BOTH),
    api!(User32, "LoadCursorA", load_cursor_a, crate::win::api::FirstUse::BOTH),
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

/// 共有のハンドルの対応 (種類、番号、ハンドル)。
///
/// 実機の win32k の共有のオブジェクトの表の並びを写した — 矢印 0x10003 から 2 ずつで、
/// カーソルは OCR の表の内部順 (hand は pin の後)、アイコンは 0x1002b から内部順
/// (application・exclamation・question・hand・asterisk・winlogo・shield)。
/// 32652 のカーソルだけは実機でも安定しないヒープのポインタなので、固有ならどの値でも
/// よい — ここでは並びの次の 0x10029 とする。
const SHARED: [(Kind, u32, u32); 25] = [
    (Kind::Cursor, 32512, 0x0001_0003),
    (Kind::Cursor, 32513, 0x0001_0005),
    (Kind::Cursor, 32514, 0x0001_0007),
    (Kind::Cursor, 32515, 0x0001_0009),
    (Kind::Cursor, 32516, 0x0001_000b),
    (Kind::Cursor, 32642, 0x0001_000d),
    (Kind::Cursor, 32643, 0x0001_000f),
    (Kind::Cursor, 32644, 0x0001_0011),
    (Kind::Cursor, 32645, 0x0001_0013),
    (Kind::Cursor, 32646, 0x0001_0015),
    (Kind::Cursor, 32648, 0x0001_0017),
    (Kind::Cursor, 32650, 0x0001_0019),
    (Kind::Cursor, 32651, 0x0001_001b),
    (Kind::Cursor, 32631, 0x0001_001d),
    (Kind::Cursor, 32649, 0x0001_001f),
    (Kind::Cursor, 32671, 0x0001_0025),
    (Kind::Cursor, 32672, 0x0001_0027),
    (Kind::Cursor, 32652, 0x0001_0029),
    (Kind::Icon, 32512, 0x0001_002b),
    (Kind::Icon, 32515, 0x0001_002d),
    (Kind::Icon, 32514, 0x0001_002f),
    (Kind::Icon, 32513, 0x0001_0031),
    (Kind::Icon, 32516, 0x0001_0033),
    (Kind::Icon, 32517, 0x0001_0035),
    (Kind::Icon, 32518, 0x0001_0037),
];

/// 共有のハンドル。
///
/// # 契約
/// - 拒む: 共有のハンドルの無い番号なら `None`
/// - 後: 並びの位置から決まる奇数のハンドル @test(the_icons_scenario_translated_matches_windows)
fn handle_of(kind: Kind, id: u32) -> Option<Hcursor> {
    for &(entry_kind, entry_id, handle) in &SHARED {
        if (entry_kind, entry_id) == (kind, id) {
            return Some(Hcursor(handle));
        }
    }
    None
}

/// 共有のハンドルの種類。
///
/// # 契約
/// - 拒む: 共有のハンドルでなければ `None`
/// - 後: そのハンドルを返す種類 @test(the_icons_scenario_translated_matches_windows)
fn shared_kind(handle: Hcursor) -> Option<Kind> {
    for &(kind, _, value) in &SHARED {
        if value == handle.0 {
            return Some(kind);
        }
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
pub fn shared_icon(handle: Hcursor) -> Option<u32> {
    for &(kind, id, value) in &SHARED {
        if value == handle.0 {
            return (kind == Kind::Icon).then_some(id);
        }
    }
    None
}

/// LoadIconA・LoadCursorA。
///
/// # 契約
/// - 拒む: 測っていない番号、モジュールでないハンドル、[`super::rescursor::load`]・[`super::rescursor::load_icon`] の拒むものなら `End`
/// - 後: モジュールが NULL なら測った表の結果 (共有のハンドル、NULL、NULL と最後のエラー)。資源のディレクトリの無いモジュールは NULL と ERROR_RESOURCE_DATA_NOT_FOUND。あるモジュールは資源のカーソル (guest/rescursor.golden) @test(the_icons_scenario_translated_matches_windows) @test(the_rescursor_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn load(ctx: &mut Ctx<'_, '_, User>, kind: Kind, module: u32, name: u32) -> Result<Reply, End> {
    if module != 0 {
        let resources = ctx.core().resources_of(module).or(Err(unsupported(kind.api(), User32Case::NotImageHandle)))?;
        return match (resources.is_some(), kind) {
            (false, Kind::Icon | Kind::Cursor) => ctx.fail(WinError::RESOURCE_DATA_NOT_FOUND, 0),
            (true, Kind::Cursor) => super::rescursor::load(ctx, module, name),
            (true, Kind::Icon) => super::rescursor::load_icon(ctx, module, name),
        };
    }
    let name = if name > u32::from(u16::MAX) {
        // 実機: 文字列の名前は # の後が十進の数ならその番号のカーソル/アイコンを読む
        // (membad プローブの cursor.hash_arrow — "#32512" は矢印の共有のハンドル)。
        // 他の文字列は graceful に ERROR_RESOURCE_NAME_NOT_FOUND で 0 (cursor.hash_bad/hash_empty)。
        let text = match super::api::name(ctx, kind.api(), name)? {
            Ok(Ok(text)) => text,
            Ok(Err(id)) => return Ok(Reply::Return(u32::from(id))),
            Err(reply) => return Ok(reply),
        };
        let Some(digits) = text.strip_prefix(b"#") else {
            return ctx.fail(WinError::RESOURCE_NAME_NOT_FOUND, 0);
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
            return ctx.fail(WinError::RESOURCE_NAME_NOT_FOUND, 0);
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
fn load_icon_a(ctx: &mut Ctx<'_, '_, User>, (module, name): (u32, u32)) -> Result<Reply, End> {
    let _at = ctx.at();
    load(ctx, Kind::Icon, module, name)
}

/// # 契約
/// - 拒む: `load` が拒むものなら `End`
/// - 後: `load` のカーソル @test(the_icons_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn load_cursor_a(ctx: &mut Ctx<'_, '_, User>, (module, name): (u32, u32)) -> Result<Reply, End> {
    let _at = ctx.at();
    load(ctx, Kind::Cursor, module, name)
}

/// # 契約
/// - 拒む: 共有のアイコンと NULL の他のハンドルなら `End`
/// - 後: 共有のアイコン (システムと資源の) は消さずに TRUE (最後のエラーは変えない)。NULL は FALSE と ERROR_INVALID_CURSOR_HANDLE @test(the_icons_scenario_translated_matches_windows) @test(the_resicon_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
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
const _: () = {
    let mut i = 0;
    while i < SHARED.len() {
        assert!(SHARED[i].2 != ARROW.0);
        i += 1;
    }
};
