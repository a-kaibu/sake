//! `GetDCEx` (Windows 実機 guest/dcex.golden)。旗の読み方は [`sake_user32_core::dcex`]。

use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::{Reply, state};
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::args::{Flags, Hrgn};
use sake_gdi32::Hgdi;
use sake_gdi32::surface::{Area, Region};
use sake_geom::Point;
use sake_user32_core::dcex::{Cut, Read, Wanted, read};
use sake_user32_core::shapes;

use super::{DcKind, WindowDc, kept_kind, screen_window};
use crate::cases::User32Case;
use crate::{Family, Hwnd, User, needs};

const API: &str = "GetDCEx";

fn refuse() -> End {
    unsupported(API, User32Case::DcEx)
}

/// `GetDCEx(hWnd, hrgnClip, flags)`。
///
/// # 契約
/// - 拒む: 測っていない旗、別のプロセスのウィンドウ、CS_OWNDC か CS_CLASSDC のウィンドウ、画面に旗か領域を添える呼び方、重なる兄弟のある CLIPSIBLINGS、親の面を借りられる子の PARENTCLIP、領域でない領域のハンドル、DC を作れないウィンドウの全体の DC なら `End`
/// - 後: CACHE が無ければ 0、無いウィンドウは最後のエラー 1400 の 0、他はウィンドウの描ける所に旗と領域の限りを置いた DC。INTERSECTRGN と EXCLUDERGN の領域は画面の座標で、呼び手の物でなくなる @test(sake::guests dcex::the_default_host_matches_windows)
pub(crate) fn get_dc_ex(ctx: &mut Ctx<'_, '_, User>, (hwnd, region, flags): (Hwnd, Hrgn, Flags)) -> Result<Reply, End> {
    let wanted = match read(flags.0) {
        Read::Cached(wanted) => wanted,
        Read::Uncached => {
            return match ctx.dll().window(hwnd.0) {
                Some(_) if kept_kind(ctx.dll(), hwnd).is_none() => Ok(Reply::Return(0)),
                Some(_) | None => Err(refuse()),
            };
        }
        Read::Unmeasured => return Err(refuse()),
    };
    if screen_window(hwnd.0) {
        let plain = wanted == Wanted { window: false, children: false, siblings: false, parent: false, cut: None };
        return if plain && region.0 == 0 { Ok(Reply::Return(needs::screen_dc(ctx)?.0)) } else { Err(refuse()) };
    }
    let Some(window) = ctx.dll().window(hwnd.0) else { return ctx.fail(WinError::INVALID_WINDOW_HANDLE, 0) };
    let owner = window.thread;
    if owner != ctx.thread() {
        crate::across::same_process(ctx, API, owner)?;
    }
    if kept_kind(ctx.dll(), hwnd).is_some() {
        return Err(refuse());
    }
    let dc = if wanted.window { whole(ctx, hwnd, region, wanted)? } else { client(ctx, hwnd, region, wanted)? };
    ctx.dll_mut().dcs.give(dc, WindowDc { hwnd, kind: DcKind::Get });
    Ok(Reply::Return(dc.0))
}

/// ウィンドウの全体の DC。枠の無い子は、クライアントの DC と同じ。
///
/// # 契約
/// - 拒む: 枠のある子、WS_CLIPCHILDREN のウィンドウ、枠の層を持てないウィンドウ、[`limits`] の拒む呼び方なら `End`。DC を作れなければ `Limit(Objects)`
/// - 後: 限りを置いた全体の DC @test(sake::guests dcex::the_default_host_matches_windows)
fn whole(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, region: Hrgn, wanted: Wanted) -> Result<Hgdi, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("確かめたウィンドウが無い"))?;
    let (style, outline, inside, family) = (window.style, window.window, window.client(), window.family);
    if matches!(family, Family::Child { .. }) && outline == inside {
        return client(ctx, hwnd, region, wanted);
    }
    if style & crate::frame::WS_CLIPCHILDREN != 0 || !needs::surfaces(ctx).1.frame(hwnd, outline) {
        return Err(refuse());
    }
    let system = limits(ctx, hwnd, region, wanted, outline)?;
    ctx.under_mut().whole_dc(hwnd, system).ok_or(End::Limit(kome::Resource::Objects))
}

/// クライアントの DC。限りの無い呼び方は後から変わる子を追い、限りのある呼び方は作るときの所に置く。
///
/// # 契約
/// - 拒む: [`limits`] の拒む呼び方なら `End`
/// - 後: クライアントの DC @test(sake::guests dcex::the_default_host_matches_windows)
fn client(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, region: Hrgn, wanted: Wanted) -> Result<Hgdi, End> {
    let inside = ctx.dll().window(hwnd.0).ok_or(state("確かめたウィンドウが無い"))?.client();
    let system = limits(ctx, hwnd, region, wanted, inside)?;
    needs::window_dc(ctx, hwnd, system)
}

/// DC の描ける所が `area` (画面の座標の長方形) の左上の座標で狭まる所。狭まらなければ `None`。領域の限りがあれば、領域は呼び手の物でなくなる。
///
/// # 契約
/// - 拒む: 重なる兄弟のある CLIPSIBLINGS、親の面を借りられる子の PARENTCLIP、領域でない領域のハンドルなら `End`
/// - 後: 子と領域を除いた所 @test(sake::guests dcex::the_default_host_matches_windows)
fn limits(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, region: Hrgn, wanted: Wanted, area: crate::Rect) -> Result<Option<Region>, End> {
    let user = ctx.dll();
    let window = user.window(hwnd.0).ok_or(state("確かめたウィンドウが無い"))?;
    let child = matches!(window.family, Family::Child { .. });
    if wanted.parent && child {
        return Err(refuse());
    }
    if wanted.siblings && child && overlaps_sibling(user, hwnd) {
        return Err(refuse());
    }
    let origin = Point { x: area.left, y: area.top };
    let (at, size) = shapes::relative(origin, area);
    let mut limit = Region::rect(Area::at(at, size));
    let mut limited = false;
    if wanted.children {
        for child in &window.children {
            let Some(child) = user.window(child.0).filter(|child| child.visible()) else { continue };
            let (at, size) = shapes::relative(origin, child.window);
            limit = limit.without(Area::at(at, size));
            limited = true;
        }
    }
    if let Some(cut) = wanted.cut {
        let given = cut_region(ctx, region, origin)?;
        limit = match cut {
            Cut::Intersect => limit.intersect_region(&given),
            Cut::Exclude => given.areas().iter().fold(limit, |left, area| left.without(*area)),
        };
        limited = true;
        needs::discard_region(ctx, Hgdi(region.0));
    }
    Ok(limited.then_some(limit))
}

/// 呼び手の領域 (画面の座標) の、`origin` を左上にした写し。
///
/// # 契約
/// - 拒む: 領域でないハンドルなら `End`
/// - 後: `origin` を引いた領域 @test(sake::guests dcex::the_default_host_matches_windows)
fn cut_region(ctx: &mut Ctx<'_, '_, User>, region: Hrgn, origin: Point<i32>) -> Result<Region, End> {
    let Some(sake_gdi32::Object::Region(held)) = ctx.under_mut().get(Hgdi(region.0)) else { return Err(refuse()) };
    let by = Point { x: i64::from(origin.x).saturating_neg(), y: i64::from(origin.y).saturating_neg() };
    Ok(held.points().offset(by))
}

/// 子 `hwnd` に、見える兄弟が重なるか。
fn overlaps_sibling(user: &User, hwnd: Hwnd) -> bool {
    let Some(window) = user.window(hwnd.0) else { return false };
    let Family::Child { parent, .. } = window.family else { return false };
    let Some(outer) = user.window(parent.0) else { return false };
    for other in &outer.children {
        if *other != hwnd && user.window(other.0).is_some_and(|other| other.visible() && !other.window.intersect(window.window).is_empty()) {
            return true;
        }
    }
    false
}
