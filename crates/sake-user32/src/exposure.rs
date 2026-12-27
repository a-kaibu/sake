//! 見えるウィンドウの中で、子を見せる・隠す・大きさを変えたときに描き直す所。
//!
//! Windows 実機 (CI の Windows Server 2025、guest/childseen.golden) で測った、WS_CLIPCHILDREN の無い親の中の子 (親の所は [`super::uncover`]):
//!
//! - 見せるか隠すと、子の長方形の所を親がその場で消し (親へ WM_ERASEBKGND)、後で親へ WM_PAINT が来る。見せた子とその見える子孫へは、
//!   親の WM_PAINT の後に WM_PAINT が来て、その BeginPaint が WM_NCPAINT (1) と WM_ERASEBKGND を送る。
//! - 左上を変えずに大きさを変えると、増えたか減った所だけを同じように描き直す。増えた所の子の WM_NCPAINT は領域のハンドルを渡す。
//!
//! WS_CLIPCHILDREN の親の中で見せた子は、その場で WM_NCPAINT (1) と WM_ERASEBKGND を受け取る (guest/sfxpress.golden の view)。親は何も
//! 受け取らない。

use super::control::Kind;
use sake_geom::{Point, Size};
use sake::end::End;
use sake::win::ctx::Ctx;
use sake_gdi32::surface::{Area, Region};
use sake::win::state;
use super::seq::{self, Param};
use sake_user32_core::paints::local;
use super::{Hwnd, Rect, Role, User, Window};

/// ウィンドウ `hwnd` の更新の領域に、画面の座標の範囲 `region` のうちクライアントの中の所を足し、消去を求める。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: `region` とクライアントの重なりが更新の領域にあり、重なりがあれば消去を求める。更新の領域があったかに依らず、重なりがあれば真 @test(sake::guests childseen::the_default_host_matches_windows)
fn renew(user: &mut User, hwnd: Hwnd, region: &Region) -> Result<bool, End> {
    let window = user.window(hwnd.0).ok_or(state("描き直すウィンドウが無い"))?;
    let (width, height) = window.client().size();
    let seen = region.offset(Point { x: i64::from(window.client().left).saturating_neg(), y: i64::from(window.client().top).saturating_neg() }).intersect(Area::at(Point { x: 0, y: 0 }, Size { width: i64::from(width), height: i64::from(height) }));
    let paint = user.paints.get_mut(hwnd).ok_or(state("描き直すウィンドウが無い"))?;
    for area in seen.areas() {
        paint.update.add(*area);
    }
    paint.erase |= !seen.is_empty();
    Ok(!seen.is_empty())
}

/// ウィンドウ `hwnd` とその見える子孫を、枠から描き直しの要るものにする (`region` は画面の座標の範囲)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: それぞれの、`region` と重なる所が更新の領域にあり、重なるゲストのクラスのものは枠も描き直す @test(sake::guests childseen::the_default_host_matches_windows)
/// - 失敗: 変えうる user — 子孫の一つが無いと分かる
fn renew_tree(user: &mut User, hwnd: Hwnd, region: &Region) -> Result<(), End> {
    let inner = super::family::visible_descendants(user, hwnd);
    for hwnd in core::iter::once(hwnd).chain(inner) {
        if renew(user, hwnd, region)? && let Some(window) = user.windows.get(&hwnd) && let Some(paint) = user.paints.get_mut(hwnd) {
            let frames = framed(window, user.roles.of(hwnd));
            paint.border.shown(frames);
        }
    }
    Ok(())
}

/// ウィンドウ `hwnd` の画面の座標の範囲と、親。
///
/// # 契約
/// - 拒む: ウィンドウか親が無ければ内部の不変条件の違反
/// - 後: ウィンドウの長方形だけの領域と、親 @test(sake::guests childseen::the_default_host_matches_windows)
fn place(user: &User, hwnd: Hwnd) -> Result<(Area, Hwnd), End> {
    let window = user.window(hwnd.0).ok_or(state("描き直す子が無い"))?;
    let parent = user.parent_of(hwnd).ok_or(state("描き直す子の親が無い"))?;
    Ok((local(window.window, Point { x: 0, y: 0 }), parent))
}

/// 子が見えたときに枠 (WM_NCPAINT) から描くか: ゲストのクラスのウィンドウ、ダイアログ、押しボタン (guest/sheettabs.golden の Button の 0x85)、
/// 縁のある一行の入力欄 (guest/editline.golden の edged)。
///
/// # 契約
/// - 後: ゲストのクラスとダイアログと押しボタンと縁のある一行の入力欄なら真 @test(sake::guests childseen::the_default_host_matches_windows) @test(sake::guests dlgpage::the_default_host_matches_windows) @test(sake::guests editline::the_default_host_matches_windows)
const fn framed(window: &Window, role: &Role) -> bool {
    match role {
        Role::Guest | Role::Dialog(_) => true,
        Role::Control(control) => matches!(control.kind, Kind::PushButton { .. }) || crate::child::nonclient::edged_field(window, role),
        Role::Derived(_) | Role::Screen => false,
    }
}

/// ウィンドウ `hwnd` の長方形 `rect` (画面の座標) の下が現れたか隠れた: そのウィンドウの描き直しを求め、WS_CLIPCHILDREN でなければ、
/// 重なる見える子孫にも描き直しを求める。
///
/// # 契約
/// - 拒む: 子孫が無くなっていれば内部の不変条件の違反
/// - 後: `rect` が `hwnd` の更新の領域にあり、WS_CLIPCHILDREN でなければ重なる子孫の更新の領域にもある @test(sake::guests dlgpage::the_default_host_matches_windows) @test(sake::guests childshow::the_default_host_matches_windows)
/// - 失敗: 変えうる user — 子孫の一つが無いと分かる
pub(super) fn uncovered(user: &mut User, hwnd: Hwnd, rect: Rect) -> Result<(), End> {
    let Some(window) = user.windows.get(&hwnd) else { return Ok(()) };
    user.paints.get_mut(hwnd).ok_or(state("描き直すウィンドウが無い"))?.uncover(window.client(), rect);
    if window.style & super::frame::WS_CLIPCHILDREN != 0 {
        return Ok(());
    }
    let region = Region::rect(local(rect, Point { x: 0, y: 0 }));
    for child in super::family::visible_descendants(user, hwnd) {
        renew_tree(user, child, &region)?;
    }
    Ok(())
}

/// 見える親の中で見せた子 `hwnd` とその見える子孫を、枠から描き直しの要るものにする。
///
/// # 契約
/// - 拒む: 子が無ければ内部の不変条件の違反
/// - 後: それぞれの見える所が更新の領域にあって消去を求め、ゲストのクラスのものは枠も描き直す @test(sake::guests childseen::the_default_host_matches_windows) @test(sake::guests childshow::the_default_host_matches_windows)
pub(super) fn appeared(user: &mut User, hwnd: Hwnd) -> Result<(), End> {
    user.invalidate_family(hwnd).ok_or(state("見せる子が無い"))?;
    let inner = super::family::visible_descendants(user, hwnd);
    for hwnd in core::iter::once(hwnd).chain(inner) {
        let dirty = user.dirty(hwnd);
        if let Some(window) = user.windows.get(&hwnd) && let Some(paint) = user.paints.get_mut(hwnd) {
            paint.border.shown(framed(window, user.roles.of(hwnd)) && dirty);
        }
    }
    Ok(())
}

/// 左上を変えずに大きさを `old` から変えた子 `hwnd` の、変わった所を描き直しの要るものにする。
///
/// # 契約
/// - 拒む: 子か親が無ければ内部の不変条件の違反
/// - 後: 前か今だけの長方形の所が親の、今だけの長方形の所が子の更新の領域にある @test(sake::guests childseen::the_default_host_matches_windows)
/// - 失敗: 変えうる user — 親の領域を足した後で子が無いと分かる
pub(super) fn resized(user: &mut User, hwnd: Hwnd, old: Rect) -> Result<(), End> {
    let (new, parent) = place(user, hwnd)?;
    let old = local(old, Point { x: 0, y: 0 });
    let grown = Region::rect(new).without(old);
    renew(user, parent, &Region::rect(old).without(new))?;
    renew(user, parent, &grown)?;
    renew_tree(user, hwnd, &grown)
}

/// 描き直す `hwnd` の WM_NCPAINT の wParam: 更新の領域 `update` がクライアントの全体なら 1、一部なら画面の座標の領域のハンドル。
///
/// # 契約
/// - 拒む: ウィンドウが無いか、領域のハンドルを作れなければ `End`
/// - 後: 上のとおり (guest/childseen.golden の whole) @test(sake::guests childseen::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 資源の表を書き換えられる形で借りる。どの資源も変えない
pub(super) fn frame_region(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, update: &Region) -> Result<Param, End> {
    let whole = seq::window_bounds(ctx, hwnd)?;
    if Region::rect(whole).areas().iter().all(|area| update.areas().iter().fold(Region::rect(*area), |left, part| left.without(*part)).is_empty()) {
        return Ok(Param::Value(1));
    }
    let client = ctx.dll().window(hwnd.0).ok_or(state("描くウィンドウが無い"))?.client();
    let region = update.offset(Point { x: i64::from(client.left), y: i64::from(client.top) });
    super::needs::region_object(ctx, region).map(Param::Region)
}

/// 大きさを変えずに `old` から動かした子 `hwnd` の、親の前か今だけの長方形の所を描き直しの要るものにする。前の長方形が親のクライアントの外
/// だった子は、写す画素が無いので子とその見える子孫も描き直す (Windows 実機 guest/minimize.golden の child.shown・child.back)。
///
/// # 契約
/// - 拒む: 子か親が無ければ内部の不変条件の違反
/// - 後: 上のとおり @test(sake::guests minimize::the_default_host_matches_windows)
/// - 失敗: 変えうる user — 親の領域を足した後で子が無いと分かる
pub(super) fn slid(user: &mut User, hwnd: Hwnd, old: Rect) -> Result<(), End> {
    let (new, parent) = place(user, hwnd)?;
    let old_area = local(old, Point { x: 0, y: 0 });
    renew(user, parent, &Region::rect(old_area).without(new))?;
    renew(user, parent, &Region::rect(new).without(old_area))?;
    if outside(user, parent, old)? {
        renew_tree(user, hwnd, &Region::rect(new))?;
    }
    Ok(())
}

/// 画面の座標の長方形 `rect` が、ウィンドウ `parent` のクライアントに全く重ならないか。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: 重ならなければ真 @test(sake::guests minimize::the_default_host_matches_windows)
pub(super) fn outside(user: &User, parent: Hwnd, rect: Rect) -> Result<bool, End> {
    let client = user.window(parent.0).ok_or(state("親のウィンドウが無い"))?.client();
    Ok(local(rect, Point { x: 0, y: 0 }).intersect(local(client, Point { x: 0, y: 0 })).is_empty())
}

/// 画面の座標の長方形 `rect` が、ウィンドウ `parent` のクライアントに収まるか。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: 収まれば真 @test(sake::guests minimize::the_default_host_matches_windows)
pub(super) fn inside(user: &User, parent: Hwnd, rect: Rect) -> Result<bool, End> {
    let client = user.window(parent.0).ok_or(state("親のウィンドウが無い"))?.client();
    let area = local(rect, Point { x: 0, y: 0 });
    Ok(area.intersect(local(client, Point { x: 0, y: 0 })) == area)
}
