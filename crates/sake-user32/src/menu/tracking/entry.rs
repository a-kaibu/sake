//! TrackPopupMenu と TrackPopupMenuEx の引数を確かめて追跡を始める。

use sake::end::End;
use sake::guest::Va;
use sake::run::PopupMenus;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, unsupported};
use sake::win::args::{Coord, Extent, Flags, Hmenu, Hwnd};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_geom::Point;
use sake_user32_core::popup::{self, Request};
use sake_user32_core::track::{MenuId, Root, Start, Track};

use super::{Finishing, Source, Tracking, advance};
use crate::User;
use crate::cases::User32Case;

/// 関数の表。
pub static APIS: [Api; 2] = [
    row!(User32, "TrackPopupMenu", track_popup_menu),
    row!(User32, "TrackPopupMenuEx", track_popup_menu_ex, crate::frame::FirstUse::UNMEASURED, loads Unmeasured),
];

/// TPMPARAMS の大きさ。
const PARAMS: u32 = 20;

/// 始める追跡の引数。
#[derive(Clone, Copy)]
struct Asked {
    api: &'static str,
    menu: u32,
    flags: u32,
    at: (i32, i32),
    /// 旗と点の意味。扱わない旗があれば `None`。
    request: Option<Request>,
    owner: Hwnd,
    /// 避ける画面の長方形 (左・上・右・下)。
    exclude: Option<[i32; 4]>,
}

/// 追跡を始める。
///
/// # 契約
/// - 拒む: 絵を描けない実行、測っていない旗とハンドル、持ち主が呼んだスレッドの前面のウィンドウでないか、追跡やキャプチャがある
/// - 後: 持ち主がキャプチャを持ち、追跡を一つ進める @test(sake::guests menupopup::the_default_host_matches_windows) @test(sake::guests menuex::the_default_host_matches_windows)
fn begin(ctx: &mut Ctx<'_, '_, User>, Asked { api, menu, flags, at: (x, y), request, owner, exclude }: Asked) -> Result<Reply, End> {
    let thread = ctx.thread();
    let user = ctx.dll();
    if user.popup_menus == PopupMenus::Unsupported {
        return Err(unsupported(api, User32Case::UndrawnPopupMenu));
    }
    let request = request.ok_or(unsupported(api, User32Case::PopupMenuArgument))?;
    if user.menus.get(menu).is_none() {
        return Err(unsupported(api, User32Case::PopupMenuArgument));
    }
    let window = user.window(owner.0).ok_or(unsupported(api, User32Case::PopupMenuArgument))?;
    if window.thread != thread || user.tracking.contains_key(&thread) || user.desktop.capture.is_some() || user.desktop.activation.foreground() != Some(owner) {
        return Err(unsupported(api, User32Case::PopupMenuOwner));
    }
    let root = Root::Popup { menu: MenuId(menu), notify: request.notify };
    let (track, effects) = Track::begin(root, Start::Popup, &Source(&user.menus));
    let tracking = Tracking { owner, track, returning: request.returning, at: (x, y), flags, exclude, popups: Vec::new(), queue: effects.into(), finished: Finishing::Open, idled: false, bar: false };
    let user = ctx.dll_mut();
    user.tracking.insert(thread, tracking);
    user.desktop.capture = Some(owner);
    advance(ctx, thread)
}

/// TrackPopupMenu。
///
/// # 契約
/// - 拒む: 予約の引数か長方形がある、[`begin`] の拒むもの (TPM_VERTICAL を含む)
/// - 後: [`begin`] @test(sake::guests menupopup::the_default_host_matches_windows)
fn track_popup_menu(ctx: &mut Ctx<'_, '_, User>, (Hmenu(menu), Flags(flags), Coord(x), Coord(y), Extent(reserved), owner, rect): (Hmenu, Flags, Coord, Coord, Extent, Hwnd, Va)) -> Result<Reply, End> {
    const API: &str = "TrackPopupMenu";
    if reserved != 0 || rect.get() != 0 {
        return Err(unsupported(API, User32Case::PopupMenuArgument));
    }
    begin(ctx, Asked { api: API, menu, flags, at: (x, y), request: popup::request(flags, Point { x, y }), owner, exclude: None })
}

/// TrackPopupMenuEx。
///
/// # 契約
/// - 拒む: 読めない TPMPARAMS、[`begin`] の拒むもの
/// - 後: cbSize が 20 でなければ 0 と ERROR_INVALID_PARAMETER。他は避ける長方形を持って [`begin`] @test(sake::guests menuex::the_default_host_matches_windows)
fn track_popup_menu_ex(ctx: &mut Ctx<'_, '_, User>, (Hmenu(menu), Flags(flags), Coord(x), Coord(y), owner, params): (Hmenu, Flags, Coord, Coord, Hwnd, Va)) -> Result<Reply, End> {
    const API: &str = "TrackPopupMenuEx";
    let exclude = if params.get() == 0 {
        None
    } else {
        let mut raw = [0u8; 20];
        abi::read_into(ctx.core().process, ctx.env(), params, &mut raw).or_unsupported(API, User32Case::PopupMenuArgument)?;
        let [size, left, top, right, bottom] = popup::words(raw);
        if size.cast_unsigned() != PARAMS {
            return ctx.fail(WinError::INVALID_PARAMETER, 0);
        }
        Some([left, top, right, bottom])
    };
    // 成功した呼び出しの最後のエラーは 0 (guest/menuex.golden)。
    ctx.set_last_error(WinError::SUCCESS)?;
    begin(ctx, Asked { api: API, menu, flags, at: (x, y), request: popup::request_ex(flags, Point { x, y }), owner, exclude })
}
