//! システムのアイコンとカーソル: LoadIconA・LoadCursorA・DestroyIcon と、システムのカーソルの DestroyCursor。
//!
//! 全て Windows 実機 (guest/icons.golden) で測った。モジュールが NULL のときの番号ごとの結果の表は build.rs が
//! guest/icons.golden から作る (`LOADED_ICONS`・`LOADED_CURSORS`)。在る番号は番号ごとに別の共有のハンドルを返し、
//! 何度呼んでも同じハンドル、DestroyIcon・DestroyCursor は TRUE を返しても消えない。始めの今のカーソル
//! ([`ARROW`]) は IDC_ARROW の共有のハンドルとは違う。資源のディレクトリの無いモジュールは NULL と
//! ERROR_RESOURCE_DATA_NOT_FOUND。

use sake_num::{Absent, OrAbsent};
use sake::guest::Va;
use sake::win::args::{Extent, Hicon, Hinstance, Number};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use super::Encoding;
use super::cursor::{ARROW, Hcursor, Mono, Usage};
use sake_user32_core::cursors::calls::SharedCursors;
use sake::end::End;
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use sake::win::error::WinError;
use sake::win::Reply;

/// アイコンの関数。
pub static APIS: [Api; 7] = [
    row!(User32, "LoadIconA", load_icon_a, crate::frame::FirstUse::BOTH),
    row!(User32, "LoadIconW", portable load_icon_w, crate::frame::FirstUse::BOTH),
    row!(User32, "LoadCursorA", load_cursor_a, crate::frame::FirstUse::BOTH),
    row!(User32, "LoadCursorW", portable load_cursor_w, crate::frame::FirstUse::BOTH),
    row!(User32, "CreateIcon", portable create_icon, crate::frame::FirstUse::CALLED),
    row!(User32, "DestroyIcon", portable destroy_icon, crate::frame::FirstUse::CALLED),
    row!(User32, "CopyIcon", portable copy_icon, crate::frame::FirstUse::CALLED),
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

/// ハンドルの今の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Standing {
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
    /// 小さいアイコンを作ったクラスが使ううちに DestroyIcon した CreateIcon のアイコン。
    Held,
    /// どれでもない (壊したアイコンも)。
    Nothing,
}

/// ハンドル `handle` の種類。
///
/// # 契約
/// - 後: ハンドルを振った関数の種類。どの表にも無ければ [`Standing::Nothing`] @test(sake::guests iconown::the_default_host_matches_windows)
#[flux_rs::spec(fn(&User, Hcursor) -> Standing)]
pub(super) fn standing(user: &User, handle: Hcursor) -> Standing {
    let cursors = &user.cursors;
    match shared_kind(handle) {
        Some(Kind::Icon) => return Standing::Stock,
        Some(Kind::Cursor) => return Standing::Cursor,
        None => {}
    }
    if super::rescursor::is_loaded_icon(user, handle) {
        Standing::Loaded
    } else if cursors.picture(handle).is_some() {
        Standing::Created
    } else if cursors.held(handle).is_some() {
        Standing::Held
    } else if user.caption_icons.is_made(handle.0) {
        Standing::Made
    } else if handle == ARROW || cursors.is_created_cursor(handle) {
        Standing::Cursor
    } else {
        Standing::Nothing
    }
}

/// 大きいアイコンから小さいアイコンを作った結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Copied {
    /// 作った。書く最後のエラー (書かなければ `None`)。
    Made(Option<WinError>),
    /// 元がアイコンでなく、作れない。
    Nothing,
}

/// 大きいアイコン `source` から小さいアイコンを作るときの最後のエラー (Windows 実機 guest/iconown.golden・seticon.golden)。
///
/// # 契約
/// - 拒む: クラスが使ううちに DestroyIcon したアイコンと、CreateIconIndirect のアイコン (Windows で測っていない) ならその場合
/// - 後: 標準のアイコンと ExtractIconA の資源のアイコン (guest/dxutwin.golden) は ERROR_INVALID_HANDLE、LoadIconA の資源のアイコンは 0、CreateIcon のアイコンは変えない。アイコンでない (壊したアイコンも) なら [`Copied::Nothing`] @test(sake::guests iconown::the_default_host_matches_windows)
#[flux_rs::spec(fn(&User, Hcursor) -> Result<Copied, User32Case>)]
pub(super) fn copied(user: &User, source: Hcursor) -> Result<Copied, User32Case> {
    Ok(match standing(user, source) {
        Standing::Stock => Copied::Made(Some(WinError::INVALID_HANDLE)),
        Standing::Loaded => Copied::Made(Some(WinError::SUCCESS)),
        Standing::Created if matches!(user.cursors.picture(source), Some(super::cursor::Picture::Resource(..))) => Copied::Made(Some(WinError::INVALID_HANDLE)),
        Standing::Created if matches!(user.cursors.picture(source), Some(super::cursor::Picture::Indirect(_) | super::cursor::Picture::Stock(_) | super::cursor::Picture::Extracted(_))) => return Err(User32Case::UnmeasuredIconPicture),
        Standing::Created => Copied::Made(None),
        Standing::Made | Standing::Cursor | Standing::Nothing => Copied::Nothing,
        Standing::Held => return Err(User32Case::DestroyedClassIcon),
    })
}

/// ハンドル `handle` がどの種類でもないか。
///
/// # 契約
/// - 後: [`standing`] が [`Standing::Nothing`] なら真 @test(sake::guests iconclass::the_default_host_matches_windows)
#[flux_rs::spec(fn(&User, Hcursor) -> bool)]
pub(super) fn is_nothing(user: &User, handle: Hcursor) -> bool {
    standing(user, handle) == Standing::Nothing
}

/// CreateIcon の大きさの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sized {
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
#[flux_rs::spec(fn(i32, i32) -> Option<Sized>)]
pub(super) const fn sized(width: i32, height: i32) -> Option<Sized> {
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
/// - 失敗: 変えうる ctx — 面を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Extent, Extent, Number, Number, Va, Va)) -> Result<Reply, End>)]
fn create_icon(ctx: &mut Ctx<'_, '_, User>, (_instance, width, height, planes, bits, and, xor): (Hinstance, Extent, Extent, Number, Number, Va, Va)) -> Result<Reply, End> {
    const API: &str = "CreateIcon";
    let (width, height) = match sized(width.0, height.0).ok_or(unsupported(API, User32Case::NegativeIconHeight))? {
        Sized::Make(width, height) => (width, height),
        Sized::Fail(Some(error)) => return ctx.fail(error, 0),
        Sized::Fail(None) => return Ok(Reply::Return(0)),
    };
    if (sake_user32_core::masks::low_byte(planes.0), sake_user32_core::masks::low_byte(bits.0)) != (1, 1) {
        return Err(unsupported(API, User32Case::ColorIcon));
    }
    let planes = match super::cursor::read_planes(ctx, (width, height), [and, xor])? {
        Ok(planes) => planes,
        Err(reply) => return Ok(reply),
    };
    let handle = ctx.dll_mut().cursors.create_icon(super::cursor::Picture::Mono(Mono { size: (width, height), planes })).ok_or(unsupported(API, User32Case::CursorHandlesExhausted))?;
    Ok(Reply::Return(handle.0))
}

/// CreateIcon のアイコン `handle` を消す。`held` はクラスが使ううちに一度 DestroyIcon したもの。
///
/// # 契約
/// - 拒む: [`super::cursor::icon_usage`] の拒む使われ方か、`held` でクラスが使わないか、その後にウィンドウを作っていない (Windows で測っていない) ならその場合
/// - 後: クラスが使わなければ消して TRUE。クラスが使えば消して FALSE で、クラスが小さいアイコンを作った後なら、次のウィンドウを作った後の `held` が TRUE @test(sake::guests iconclass::the_default_host_matches_windows) @test(sake::guests iconown::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(sake::guests iconclass::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut User, Hcursor, bool) -> Result<Reply, User32Case>)]
fn destroy_created(user: &mut User, handle: Hcursor, held: bool) -> Result<Reply, User32Case> {
    let usage = super::cursor::icon_usage(&user.local.classes, handle)?;
    let (gone, keep) = destroyed(usage, held.then(|| user.cursors.held(handle) == Some(true)))?;
    let cursors = &mut user.cursors;
    cursors.release(handle);
    if keep {
        cursors.hold(handle);
    }
    Ok(Reply::Return(if gone { TRUE } else { FALSE }))
}

/// CreateIcon のアイコンの DestroyIcon の答え (TRUE か) と、まだ覚えておくか。`held` は、クラスが使ううちに一度 DestroyIcon したもの
/// なら、その後にウィンドウを作ったか。
///
/// # 契約
/// - 拒む: 一度 DestroyIcon したアイコンで、小さいアイコンを作ったクラスが使わないか、その後にウィンドウを作っていない (Windows で測っていない) ならその場合
/// - 後: クラスが使わなければ TRUE、使えば FALSE。覚えておくのは、小さいアイコンを作ったクラスが使う最初の DestroyIcon だけ。次のウィンドウの後の二度目は TRUE @kani(user_icon_destroyed)
#[flux_rs::spec(fn(Usage, Option<bool>) -> Result<(bool, bool), User32Case>)]
pub(super) const fn destroyed(usage: Usage, held: Option<bool>) -> Result<(bool, bool), User32Case> {
    match (usage, held) {
        (Usage::Free, None) | (Usage::Shown, Some(true)) => Ok((true, false)),
        (Usage::Registered, None) => Ok((false, false)),
        (Usage::Shown, None) => Ok((false, true)),
        (Usage::Free | Usage::Registered, Some(_)) | (Usage::Shown, Some(false)) => Err(User32Case::DestroyedClassIcon),
    }
}

/// # 契約
/// - 拒む: 始めの今のカーソルか選んでいる今のカーソルと、大きいアイコンから作った小さいアイコンのハンドル、[`super::cursor::icon_usage`] の拒むもの、クラスが使ううちに壊してからウィンドウを作っていないアイコンなら `End`
/// - 後: 共有のアイコン (システムと資源の) は消さずに TRUE、CreateIcon のアイコンは消して TRUE (どちらも最後のエラーは変えない)。クラスの大きいアイコンなら、消して FALSE (最後のエラーは変えない)。ただしクラスが小さいアイコンを作った後なら、次のウィンドウを作った後の DestroyIcon がもう一度 TRUE @test(sake::guests iconclass::the_default_host_matches_windows)。作ったカーソルは消して TRUE @test(sake::guests iconmade::the_default_host_matches_windows)。NULL とハンドルでない値は FALSE と ERROR_INVALID_CURSOR_HANDLE @test(sake::guests iconown::the_default_host_matches_windows) @test(sake::translated guest::icons::the_translated_run_matches_windows) @test(sake::translated guest::resicon::the_translated_run_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hicon,)) -> Result<Reply, End>)]
fn destroy_icon(ctx: &mut Ctx<'_, '_, User>, (icon,): (Hicon,)) -> Result<Reply, End> {
    const API: &str = "DestroyIcon";
    let handle = Hcursor(icon.0);
    match standing(ctx.dll(), handle) {
        Standing::Stock | Standing::Loaded => Ok(Reply::Return(TRUE)),
        standing @ (Standing::Created | Standing::Held) => destroy_created(ctx.dll_mut(), handle, standing == Standing::Held).map_err(|case| unsupported(API, case)),
        Standing::Nothing => ctx.fail(WinError::INVALID_CURSOR_HANDLE, FALSE),
        Standing::Cursor if ctx.dll().cursors.removable(handle) => {
            ctx.dll_mut().cursors.destroy(handle);
            Ok(Reply::Return(TRUE))
        }
        // 共有のカーソル (システムと資源の) は消さずに TRUE (guest/copyrest.golden の arrow)。
        Standing::Cursor if shared_cursors().contains(handle) || ctx.dll().cursors.is_loaded(handle) => Ok(Reply::Return(TRUE)),
        Standing::Made | Standing::Cursor => Err(unsupported(API, User32Case::NotSharedIcon)),
    }
}

/// `CopyIcon(icon)`。
///
/// # 契約
/// - 拒む: 大きいアイコンから作った小さいアイコンとクラスが使ううちに壊したアイコン (写しを Windows で測っていない) と、ハンドルが尽きれば `Unsupported`
/// - 後: 作ったカーソルはカーソルの写し、他のアイコンとカーソルは DestroyIcon で壊せる新しいハンドルの写し @test(sake::guests copyrest::the_default_host_matches_windows)。アイコンでない値は 0 と ERROR_INVALID_CURSOR_HANDLE @test(sake::guests drawicon::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hicon,)) -> Result<Reply, End>)]
fn copy_icon(ctx: &mut Ctx<'_, '_, User>, (icon,): (Hicon,)) -> Result<Reply, End> {
    const API: &str = "CopyIcon";
    let handle = Hcursor(icon.0);
    let kind = standing(ctx.dll(), handle);
    if kind == Standing::Nothing {
        return ctx.fail(WinError::INVALID_CURSOR_HANDLE, 0);
    }
    let cursors = &ctx.dll().cursors;
    let copy = match (kind, cursors.drawn(handle).cloned()) {
        // カーソルの写しはカーソル (guest/copyrest.golden の created.cursor)。
        (_, Some(cursor)) => ctx.dll_mut().cursors.insert(cursor),
        (kind, None) => {
            let picture = match kind {
                Standing::Created => cursors.picture(handle).cloned().ok_or(sake::win::state("作ったアイコンが表に無い"))?,
                Standing::Stock | Standing::Cursor => super::cursor::Picture::Stock(handle),
                Standing::Loaded => cursors.icon_group(handle).map(|(module, name)| super::cursor::Picture::Resource(module, name, None)).ok_or(sake::win::state("資源のアイコンの組が無い"))?,
                Standing::Held | Standing::Made | Standing::Nothing => return Err(unsupported(API, User32Case::UnmeasuredIconPicture)),
            };
            ctx.dll_mut().cursors.create_icon(picture)
        }
    };
    let copy = copy.ok_or(unsupported(API, User32Case::CursorHandlesExhausted))?;
    Ok(Reply::Return(copy.0))
}

/// 始めの今のカーソルは共有のハンドルと重ならない。
const _: () = assert!(ARROW.0 < FIRST_SHARED);
