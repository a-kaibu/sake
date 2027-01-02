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
use super::place::spanned;
use super::seq::{self, Param};
use sake_user32_core::paints::local;
use super::{Hwnd, Rect, Role, User, Window};
use super::grow::area;
use sake::win::api::unsupported;
use sake_user32_core::order::Reach;
use sake_user32_core::redraw::{Resize, redraws_whole};

/// ウィンドウ `hwnd` の更新の領域に、画面の座標の範囲 `region` のうちクライアントの中の所を足し、消去を求める。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: `region` とクライアントの重なりが更新の領域にあり、重なりがあれば消去を求める。更新の領域があったかに依らず、重なりがあれば真 @test(sake::guests childseen::the_default_host_matches_windows)
fn renew(user: &mut User, hwnd: Hwnd, region: &Region) -> Result<bool, End> {
    let window = user.window(hwnd.0).ok_or(state("描き直すウィンドウが無い"))?;
    let (width, height) = window.client().size();
    let seen = region.offset(sake_user32_core::shapes::backwards(Point { x: window.client().left, y: window.client().top })).intersect(Area::at(Point { x: 0, y: 0 }, Size { width: i64::from(width), height: i64::from(height) }));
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
    let inner = user.windows.visible_descendants(hwnd);
    for hwnd in core::iter::once(hwnd).chain(inner) {
        if renew(user, hwnd, region)? && let Some(window) = user.windows.get(&hwnd) && let Some(paint) = user.paints.get_mut(hwnd) {
            let frames = framed(window, user.roles.of(hwnd));
            paint.border.shown(frames);
        }
    }
    Ok(())
}

/// 大きさを替えた `hwnd` を、その場で描かずに次の WM_PAINT で消去と枠から描くものにする。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: その場で描くための枠の領域を忘れ、更新の領域があれば消去と枠の描き直しを残す @test(sake::guests movedirty::the_default_host_matches_windows)
pub(super) fn postponed(user: &mut User, hwnd: Hwnd) -> Result<(), End> {
    user.exposed.remove(&hwnd);
    let dirty = user.dirty(hwnd);
    let window = user.window(hwnd.0).ok_or(state("描き直す子が無い"))?;
    let frames = framed(window, user.roles.of(hwnd)) && dirty;
    let paint = user.paints.get_mut(hwnd).ok_or(state("描き直す子が無い"))?;
    paint.erase |= dirty;
    paint.border.shown(frames);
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
    for child in user.windows.visible_descendants(hwnd) {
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
    let inner = user.windows.visible_descendants(hwnd);
    for hwnd in core::iter::once(hwnd).chain(inner) {
        let dirty = user.dirty(hwnd);
        if let Some(window) = user.windows.get(&hwnd) && let Some(paint) = user.paints.get_mut(hwnd) {
            paint.border.shown(framed(window, user.roles.of(hwnd)) && dirty);
        }
    }
    Ok(())
}

/// 枠を変えた開いた子 `hwnd` と親の描き直し。親は子の長方形の所を、子は前のクライアント `old` と今のクライアントの違う所 (棒の帯) を
/// 枠から描き直し、クライアントが広がったときだけ背景を消す (Windows 実機 guest/paneadd.golden)。
///
/// # 契約
/// - 拒む: 子か親が無ければ内部の不変条件の違反
/// - 後: 親の更新の領域に子の長方形があり、子の更新の領域は違う所だけ @test(sake::guests paneadd::the_default_host_matches_windows)
/// - 失敗: 変えうる user — 親の領域を足した後で子が無いと分かる
pub(super) fn rebarred(user: &mut User, hwnd: Hwnd, old: Rect) -> Result<(), End> {
    let parent = user.parent_of(hwnd).ok_or(state("描き直す子の親が無い"))?;
    let (around, whole) = (user.window(parent.0).ok_or(state("描き直す子の親が無い"))?.client(), user.window(hwnd.0).ok_or(state("描き直す子が無い"))?.window);
    user.paints.get_mut(parent).ok_or(state("描き直すウィンドウが無い"))?.uncover(around, whole);
    let new = user.window(hwnd.0).ok_or(state("描き直す子が無い"))?.client();
    let origin = Point { x: new.left, y: new.top };
    let (before, after) = (Region::rect(local(old, origin)), Region::rect(local(new, origin)));
    let grown = after.clone().without(local(old, origin));
    let paint = user.paints.get_mut(hwnd).ok_or(state("描き直すウィンドウが無い"))?;
    paint.erase = !grown.is_empty();
    paint.update.replace(if grown.is_empty() { before.without(local(new, origin)) } else { grown });
    paint.border.shown(true);
    Ok(())
}

/// スクロールバーが出入りした一覧 `hwnd`: 更新の領域は今のクライアントの中だけに残り、見出しの帯 (高さ `band`) が加わる (Windows 実機
/// guest/listscroll.golden の inserted)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: 上の領域 @test(sake::guests listscroll::the_default_host_matches_windows)
pub(super) fn rebarred_list(user: &mut User, hwnd: Hwnd, band: u32) -> Result<(), End> {
    clip(user, hwnd)?;
    let window = user.window(hwnd.0).ok_or(state("描き直す一覧が無い"))?;
    let (width, _) = window.client().size();
    let paint = user.paints.get_mut(hwnd).ok_or(state("描き直すウィンドウが無い"))?;
    // バーは次の描画の WM_NCPAINT で描く。
    paint.border.shown(true);
    if band != 0 {
        paint.update.add(Area { left: 0, top: 0, right: i64::from(width), bottom: i64::from(band) });
    }
    Ok(())
}

/// `old` の大きさで `new` の左上にある長方形: 左上も替える子で、前の画素が運ばれる所。
///
/// # 契約
/// - 後: 左上は `new`、大きさは `old` @test(sake::guests movefocus::the_default_host_matches_windows)
pub(crate) const fn carried(old: Rect, new: Rect) -> Rect {
    let [_, _, width, height] = seq::position(old);
    spanned([new.left, new.top, width, height])
}

/// 左上か大きさを替える前の子。
#[derive(Clone, Copy, Debug)]
pub(super) struct Before {
    /// 長方形 (画面の座標)。
    pub(super) window: Rect,
    /// クライアントの大きさ。
    pub(super) client: Size<u32>,
    /// 描き直しを待っていたか。
    pub(super) waited: bool,
}

/// クライアントの大きさが `before` だった子を、クラスの様式が全体を描き直すものか ([`redraws_whole`])。
fn redrawn(user: &User, hwnd: Hwnd, before: Size<u32>) -> Result<bool, End> {
    let window = user.window(hwnd.0).ok_or(state("描き直す子が無い"))?;
    let class = user.local.classes.get(&window.atom).ok_or(state("子のクラスが無い"))?.style;
    let (width, height) = window.client().size();
    Ok(redraws_whole(Resize { class, before, after: Size { width, height } }))
}

/// 左上か大きさを `old` から変えた子 `hwnd` の、変わった所を描き直しの要るものにする。画素は左上をそろえて運ぶので、子に新しく要るのは
/// 広がった分だけ (Windows 実機 guest/movefocus.golden の parent と moved)。前の長方形が親のクライアントの外だった子は、写す画素が無いので
/// 全体を描き直す (guest/minimize.golden の child.shown・child.back、guest/movebutton.golden の enter・back)。
///
/// # 契約
/// - 拒む: 子か親が無ければ内部の不変条件の違反
/// - 後: 前だけの長方形の所が親と兄弟の更新の領域にあり、広がった所 (前の長方形が外か、全体を描き直すクラスなら全体) が親と子の更新の領域にある @test(sake::guests childseen::the_default_host_matches_windows) @test(sake::guests movefocus::the_default_host_matches_windows) @test(sake::guests minimize::the_default_host_matches_windows) @test(sake::guests resizeclass::the_default_host_matches_windows)
/// - 失敗: 変えうる user — 親の領域を足した後で子が無いと分かる
pub(super) fn resized(user: &mut User, hwnd: Hwnd, before: Before) -> Result<(), End> {
    let Before { window: old, client, waited } = before;
    let (new, parent) = place(user, hwnd)?;
    let whole = redrawn(user, hwnd, client)?;
    // この列が枠をその場で描くなら、全体を描き直すクラスの枠の領域はウィンドウの全体。
    if whole && user.exposed.contains_key(&hwnd) {
        let window = user.window(hwnd.0).ok_or(state("描き直す子が無い"))?.window;
        let frame = super::reshape::on_ancestors(user, hwnd, Region::rect(area(window)));
        user.exposed.insert(hwnd, frame);
    }
    // 描き直しを待っていた子は、今の全体と見える子を描き直す (Windows 実機 guest/movedirty.golden の dirty)。
    let now = user.window(hwnd.0).ok_or(state("描き直す子が無い"))?.window;
    let grown = Region::rect(new).without(local(carried(old, now), Point { x: 0, y: 0 }));
    let uncovered = Region::rect(local(old, Point { x: 0, y: 0 })).without(new);
    renew(user, parent, &uncovered)?;
    // 子が下から外へ出た兄弟は、現れた所を描き直す (guest/movefocus.golden の under・over の other)。
    let siblings = user.window(parent.0).ok_or(state("描き直す子の親が無い"))?.children.clone();
    for sibling in siblings {
        if sibling != hwnd && user.window(sibling.0).is_some_and(Window::visible) {
            renew_tree(user, sibling, &uncovered)?;
        }
    }
    let mut exposed = if waited || whole || outside(user, parent, old)? { Region::rect(new) } else { grown };
    // 大きくして重なった兄弟は描き直す。子が切り抜く上の兄弟の所は子と親にも残さない (guest/movefocus.golden の onto)。
    let mut entered = Vec::new();
    if !area(old).is_empty() {
        for (sibling, reach) in crate::child::shift::crossed(user, hwnd, now).map_err(|case| unsupported("SetWindowPos", case))? {
            match reach {
                Reach::Renewed => entered.push(sibling),
                Reach::Masked => exposed = exposed.without(local(user.window(sibling.0).ok_or(state("重なる兄弟が無い"))?.window, Point { x: 0, y: 0 })),
            }
        }
    }
    for sibling in entered {
        renew_tree(user, sibling, &exposed)?;
    }
    renew(user, parent, &exposed)?;
    renew_tree(user, hwnd, &exposed)?;
    clip(user, hwnd)
}

/// ウィンドウ `hwnd` と見える子孫の更新の領域を、今のクライアントと先祖のクライアントの中だけにする。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: 更新の領域はクライアントと先祖のクライアントの中だけ (Windows 実機 guest/movefocus.golden の waiting、guest/movedirty.golden の flat)
///   @test(sake::guests movefocus::the_default_host_matches_windows) @test(sake::guests movedirty::the_default_host_matches_windows)
fn clip(user: &mut User, hwnd: Hwnd) -> Result<(), End> {
    for at in core::iter::once(hwnd).chain(user.windows.visible_descendants(hwnd)) {
        let client = user.window(at.0).ok_or(state("描き直すウィンドウが無い"))?.client();
        let inside = super::reshape::on_ancestors(user, at, Region::rect(local(client, Point { x: 0, y: 0 })));
        let origin = sake_user32_core::shapes::backwards(Point { x: client.left, y: client.top });
        let paint = user.paints.get_mut(at).ok_or(state("描き直すウィンドウが無い"))?;
        paint.update.clip(&inside.offset(origin));
        if paint.update.is_empty() {
            paint.erase = false;
        }
    }
    Ok(())
}

/// 描き直す `hwnd` の WM_NCPAINT の wParam: 更新の領域 `update` がクライアントの全体なら 1、一部なら画面の座標の領域のハンドル。
///
/// # 契約
/// - 拒む: ウィンドウが無いか、領域のハンドルを作れなければ `End`
/// - 後: 上のとおり (guest/childseen.golden の whole) @test(sake::guests childseen::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 資源の表を書き換えられる形で借りる。どの資源も変えない
pub(super) fn frame_region(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, update: &Region) -> Result<Param, End> {
    let bounds = seq::window_bounds(ctx, hwnd)?;
    let client = ctx.dll().window(hwnd.0).ok_or(state("描くウィンドウが無い"))?.client();
    let origin = Point { x: i64::from(client.left), y: i64::from(client.top) };
    // 全体かは、先祖のクライアントに隠れない所で決める (Windows 実機 guest/movefocus.golden の waiting の other)。
    let seen = super::reshape::on_ancestors(ctx.dll(), hwnd, Region::rect(bounds).offset(origin));
    let region = update.offset(origin);
    if seen.areas().iter().all(|area| region.areas().iter().fold(Region::rect(*area), |left, part| left.without(*part)).is_empty()) {
        return Ok(Param::Value(1));
    }
    super::needs::region_object(ctx, region).map(Param::Region)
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
