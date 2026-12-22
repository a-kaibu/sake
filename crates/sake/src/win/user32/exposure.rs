//! 見えるウィンドウの中で、子を見せる・隠す・大きさを変えたときに描き直す所。
//!
//! Windows 実機 (CI の Windows Server 2025、guest/childseen.golden) で測った、WS_CLIPCHILDREN の無い親の中の子:
//!
//! - 見せるか隠すと、子の長方形の所を親がその場で消し (親へ WM_ERASEBKGND)、後で親へ WM_PAINT が来る。見せた子とその見える子孫へは、
//!   親の WM_PAINT の後に WM_PAINT が来て、その BeginPaint が WM_NCPAINT (1) と WM_ERASEBKGND を送る。
//! - 左上を変えずに大きさを変えると、増えたか減った所だけを同じように描き直す。増えた所の子の WM_NCPAINT は領域のハンドルを渡す。
//!
//! WS_CLIPCHILDREN の親の中で見せた子は、その場で WM_NCPAINT (1) と WM_ERASEBKGND を受け取る (guest/sfxpress.golden の view)。親は何も
//! 受け取らない。

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::gdi32::surface::{Area, Region};
use crate::win::state;
use super::defproc::{WM_ERASEBKGND, WM_NCPAINT};
use super::seq::{self, Check, Param, Send, Step};
use super::{Hwnd, Rect, Role, User};

/// 画面の座標の長方形 `rect` の、左上が画面の `origin` の座標での範囲。
///
/// # 契約
/// - 後: 四辺から `origin` を引いた範囲 (64 ビットなので回らない) @kani(user_exposure_within)
///
/// 篩型で絞らない: 座標はどの値でも (広げて引くだけ)
#[must_use]
#[flux_rs::spec(fn(Rect, (i32, i32)) -> Area)]
pub(super) fn within(rect: Rect, (x, y): (i32, i32)) -> Area {
    let (x, y) = (i64::from(x), i64::from(y));
    let side = |value: i32, origin: i64| i64::from(value).saturating_sub(origin);
    Area { left: side(rect.left, x), top: side(rect.top, y), right: side(rect.right, x), bottom: side(rect.bottom, y) }
}

/// ウィンドウ `hwnd` の更新の領域に、画面の座標の範囲 `region` のうちクライアントの中の所を足し、消去を求める。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: `region` とクライアントの重なりが更新の領域にあり、重なりがあれば消去を求める。更新の領域があったかに依らず、重なりがあれば真 @test(sake::guests childseen::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
fn renew(user: &mut User, hwnd: Hwnd, region: &Region) -> Result<bool, End> {
    let window = user.windows.get_mut(&hwnd).ok_or(state("描き直すウィンドウが無い"))?;
    let (width, height) = window.client.size();
    let seen = region.offset(i64::from(window.client.left).saturating_neg(), i64::from(window.client.top).saturating_neg()).intersect(Area::at(0, 0, i64::from(width), i64::from(height)));
    for area in seen.areas() {
        window.update.add(*area);
    }
    window.erase |= !seen.is_empty();
    Ok(!seen.is_empty())
}

/// ウィンドウ `hwnd` とその見える子孫を、枠から描き直しの要るものにする (`region` は画面の座標の範囲)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: それぞれの、`region` と重なる所が更新の領域にあり、重なるゲストのクラスのものは枠も描き直す @test(sake::guests childseen::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 変えうる user — 子孫の一つが無いと分かる
fn renew_tree(user: &mut User, hwnd: Hwnd, region: &Region) -> Result<(), End> {
    let inner = super::family::visible_descendants(user, hwnd);
    for hwnd in core::iter::once(hwnd).chain(inner) {
        if renew(user, hwnd, region)? && let Some(window) = user.windows.get_mut(&hwnd) {
            window.unframed = window.role == Role::Guest;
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
    Ok((within(window.window, (0, 0)), parent))
}

/// 見せた子 `hwnd` の所を、親と、子とその見える子孫の描き直しの要るものにする。
///
/// # 契約
/// - 拒む: 子か親が無ければ内部の不変条件の違反
/// - 後: このモジュールの初めに書いた所が更新の領域にある @test(sake::guests childseen::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 変えうる user — 親の領域を足した後で子孫の一つが無いと分かる
pub(super) fn covered(user: &mut User, hwnd: Hwnd) -> Result<(), End> {
    let (area, parent) = place(user, hwnd)?;
    let region = Region::rect(area);
    renew(user, parent, &region)?;
    renew_tree(user, hwnd, &region)
}

/// 隠した子 `hwnd` の所を、親の描き直しの要るものにする。
///
/// # 契約
/// - 拒む: 子か親が無ければ内部の不変条件の違反
/// - 後: 子の長方形と親のクライアントの重なりが親の更新の領域にある @test(sake::guests childseen::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
pub(super) fn uncovered(user: &mut User, hwnd: Hwnd) -> Result<(), End> {
    let (area, parent) = place(user, hwnd)?;
    renew(user, parent, &Region::rect(area)).map(|_| ())
}

/// 左上を変えずに大きさを `old` から変えた子 `hwnd` の、変わった所を描き直しの要るものにする。
///
/// # 契約
/// - 拒む: 子か親が無ければ内部の不変条件の違反
/// - 後: 前か今だけの長方形の所が親の、今だけの長方形の所が子の更新の領域にある @test(sake::guests childseen::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 変えうる user — 親の領域を足した後で子が無いと分かる
pub(super) fn resized(user: &mut User, hwnd: Hwnd, old: Rect) -> Result<(), End> {
    let (new, parent) = place(user, hwnd)?;
    let old = within(old, (0, 0));
    let grown = Region::rect(new).without(old);
    renew(user, parent, &Region::rect(old).without(new))?;
    renew(user, parent, &grown)?;
    renew_tree(user, hwnd, &grown)
}

/// 親 `parent` の消去を今送る段と、描いた面を見せる段。
///
/// # 契約
/// - 後: 更新の領域だけへ描く DC の WM_ERASEBKGND を親へ送る段 @test(sake::guests childseen::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd) -> Step)]
pub(super) const fn erase_step(parent: Hwnd) -> Step {
    Step::Send(Send { hwnd: parent, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(parent) })
}

/// 描き直す `hwnd` の WM_NCPAINT の wParam: 更新の領域 `update` がクライアントの全体なら 1、一部なら画面の座標の領域のハンドル。
///
/// # 契約
/// - 拒む: ウィンドウが無いか、領域のハンドルを作れなければ `End`
/// - 後: 上のとおり (guest/childseen.golden の whole) @test(sake::guests childseen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 資源の表を書き換えられる形で借りる。どの資源も変えない
pub(super) fn frame_region(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, update: &Region) -> Result<Param, End> {
    let whole = seq::window_bounds(ctx, hwnd)?;
    if Region::rect(whole).areas().iter().all(|area| update.areas().iter().fold(Region::rect(*area), |left, part| left.without(*part)).is_empty()) {
        return Ok(Param::Value(1));
    }
    let client = ctx.dll().window(hwnd.0).ok_or(state("描くウィンドウが無い"))?.client;
    let region = update.offset(i64::from(client.left), i64::from(client.top));
    super::needs::lent_region(ctx, region).map(Param::Region)
}

/// `hwnd` へ WM_NCPAINT を送る段 (`region` は [`frame_region`] の wParam)。
///
/// # 契約
/// - 後: 結果を使わない WM_NCPAINT の段 @test(sake::guests childseen::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, Param) -> Step)]
pub(super) const fn frame_step(hwnd: Hwnd, region: Param) -> Step {
    Step::Send(Send { hwnd, message: WM_NCPAINT, wparam: region, lparam: Param::Value(0), check: Check::Nothing })
}

#[cfg(kani)]
mod proofs;
