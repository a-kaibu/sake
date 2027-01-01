//! 見える親の中の見える子の左上と大きさを替える段 (Windows 実機 guest/movetree.golden・childseen.golden・minimize.golden・movefocus.golden)。
//!
//! WM_WINDOWPOSCHANGING (と、大きさが変われば WM_NCCALCSIZE) の後、親を WM_ERASEBKGND で消して描き直しを求め、
//! WM_WINDOWPOSCHANGED を送る。WS_CLIPCHILDREN の親の中で広げた子は、親の後に子の枠と中も消す。他の子は広がった所を
//! 次の WM_PAINT で描く。縮めた子と、大きさを変えずに動かした子は描かない。

use sake::end::End;
use sake::win::state;
use sake_gdi32::regions::{Mode, combine_scanline};
use sake_user32_core::redraw::{Resize, redraws_whole};
use crate::exposure;
use crate::grow::area;
use crate::input::api::WM_NCPAINT;
use crate::seq::{Check, Effect, Param, Send, Step};
use crate::{Hwnd, Rect, User};

/// 見える子 `hwnd` を `old` から `new` にするとき、この列で描き直す親。子を切り抜かない子で、大きさがあり、描き直しを待つ子を切り抜く親の中でないもの。大きさの無い子は、子の無いものなら子の枠と中を描く列 (guest/rebarshow.golden)、子を持つものはこの列 (guest/movedirty.golden の grown)。子を切り抜く親に待つ領域があれば、子の枠と中を描き直す列 (guest/formstay.golden)。切り抜かない親は待つ領域があっても
/// この列 (guest/movefocus.golden の waiting)。
///
/// # 契約
/// - 後: 上の形なら親、他は `None` @test(sake::guests movetree::the_default_host_matches_windows) @test(sake::guests formstay::the_default_host_matches_windows)
pub(crate) fn repaints(user: &User, hwnd: Hwnd, old: Rect) -> Option<Hwnd> {
    // 枠を持ち子を切り抜く子 (帯を持つ ReBar) は、子の枠と中を描く列 (guest/rebarshow.golden)。枠の無いものは他の子と同じ (guest/movedirty.golden)。
    let framed = user.window(hwnd.0).is_some_and(|window| window.window != window.client() && !window.children.is_empty());
    let empty = area(old).is_empty() && user.window(hwnd.0).is_some_and(|window| window.children.is_empty());
    user.parent_of(hwnd).filter(|parent| !(framed && super::super::clips_children(user, hwnd) || empty || user.dirty(*parent) && super::super::clips_children(user, *parent)))
}

/// ウィンドウ `hwnd` をその場で消さないか: 子を切り抜かない先祖に描き直し待ちがあれば、その先祖の WM_PAINT の後で描く
/// (Windows 実機 guest/movedirty.golden の nested)。子を切り抜く先祖の待ちは子を描かないので数えない。
///
/// # 契約
/// - 後: 上の形の先祖があれば真 @test(sake::guests movedirty::the_default_host_matches_windows) @test(sake::guests formstay::the_default_host_matches_windows)
pub(crate) fn deferred(user: &User, hwnd: Hwnd) -> bool {
    let mut at = hwnd;
    while let Some(parent) = user.parent_of(at) {
        if user.dirty(parent) && !super::super::clips_children(user, parent) {
            return true;
        }
        at = parent;
    }
    false
}

/// 子のクライアントの今の大きさ。
fn client_size(user: &User, hwnd: Hwnd) -> Result<sake_geom::Size<u32>, End> {
    let (width, height) = user.window(hwnd.0).ok_or(state("大きさを替える子が無い"))?.client().size();
    Ok(sake_geom::Size { width, height })
}

/// 大きさを変えずに `old` から動かす子の段。`changed` は WM_WINDOWPOSCHANGED の段。
///
/// # 契約
/// - 拒む: 親が無ければ内部の不変条件の違反
/// - 後: 子を運び、親が最小化していなければ親を消し、前の長方形が親のクライアントの外だった子は枠と中も消してから `changed` を送る @test(sake::guests movetree::the_default_host_matches_windows) @test(sake::guests minimize::the_default_host_matches_windows)
#[flux_rs::spec(fn(&User, (Hwnd, Hwnd), Rect, Step) -> Result<Vec<Step>, End>)]
pub(crate) fn slid(user: &User, (hwnd, parent): (Hwnd, Hwnd), old: Rect, changed: Step) -> Result<Vec<Step>, End> {
    let mut steps = vec![Step::Effect(Effect::Slide(hwnd))];
    let shows = !user.iconics.minimized(parent);
    if shows {
        steps.push(Step::Effect(Effect::Resized { hwnd, old, client: client_size(user, hwnd)?, waited: user.dirty(hwnd) }));
        if !deferred(user, parent) {
            steps.push(super::super::erase(parent));
        }
        if exposure::outside(user, parent, old)? && !deferred(user, hwnd) {
            let frame = Send { hwnd, message: WM_NCPAINT, wparam: Param::Value(1), lparam: Param::Value(0), check: Check::FramePainted(hwnd) };
            steps.extend([Step::Effect(Effect::Framed(hwnd)), Step::Send(frame), super::super::erase(hwnd)]);
        }
    }
    steps.push(changed);
    if shows {
        steps.push(Step::Effect(Effect::Present(hwnd)));
    }
    Ok(steps)
}

/// 大きさを `old` から `new` にする子の段 (左上も変えうる)。`around` は WM_NCCALCSIZE と WM_WINDOWPOSCHANGED の段。WS_CLIPCHILDREN の
/// 親の中で、広げた子か枠 (クライアントの外) のある子は、親の後に枠と中も描き直す。
///
/// # 契約
/// - 拒む: 子か親が無ければ内部の不変条件の違反
/// - 後: `around` の間で、親が最小化していなければ変わった所の描き直しを求め、変わった所が親のクライアントに掛かれば親を消す
///   @test(sake::guests movetree::the_default_host_matches_windows) @test(sake::guests formstay::the_default_host_matches_windows) @test(sake::guests childseen::the_default_host_matches_windows)
#[flux_rs::spec(fn(&User, (Hwnd, Hwnd), (Rect, Rect), [Step; 2]) -> Result<Vec<Step>, End>)]
pub(crate) fn resized(user: &User, (hwnd, parent): (Hwnd, Hwnd), (old, new): (Rect, Rect), around: [Step; 2]) -> Result<Vec<Step>, End> {
    let [calculate, changed] = around;
    let shows = !user.iconics.minimized(parent);
    let mut steps = vec![calculate, Step::Effect(Effect::Resized { hwnd, old, client: client_size(user, hwnd)?, waited: user.dirty(hwnd) })];
    if shows {
        let client = area(user.window(parent.0).ok_or(state("親のウィンドウが無い"))?.client());
        let differs = combine_scanline(&[area(old)], &[area(new)], Mode::Xor);
        if !differs.intersect(client).is_empty() && !deferred(user, parent) {
            steps.push(super::super::erase(parent));
        }
        if repaints_child(user, hwnd, parent, (old, new))? && !deferred(user, hwnd) {
            let mut painted = crate::reshape::repaint(hwnd, false);
            painted.insert(1, Step::Effect(Effect::Framed(hwnd)));
            steps.extend(painted);
        }
    }
    steps.push(changed);
    if shows {
        steps.push(Step::Effect(Effect::Present(hwnd)));
    }
    Ok(steps)
}

/// 大きさを替える子の枠と中を、WM_WINDOWPOSCHANGED の前に描き直すか。
///
/// # 契約
/// - 拒む: 子が無ければ内部の不変条件の違反
/// - 後: WS_CLIPCHILDREN の親の中で、子が広がるか、子にクライアントの外があるか、全体を描き直すクラスなら真 @test(sake::guests resizeclass::the_default_host_matches_windows)
pub(crate) fn repaints_child(user: &User, hwnd: Hwnd, parent: Hwnd, (old, new): (Rect, Rect)) -> Result<bool, End> {
    let window = user.window(hwnd.0).ok_or(state("大きさを替える子が無い"))?;
    let grown = combine_scanline(&[area(new)], &[area(exposure::carried(old, new))], Mode::Diff);
    let framed = window.window != window.client();
    let class = user.local.classes.get(&window.atom).ok_or(state("子のクラスが無い"))?.style;
    let [before, after] = [old, new].map(|rect| {
        let (width, height) = rect.size();
        sake_geom::Size { width, height }
    });
    Ok(super::super::clips_children(user, parent) && (!grown.is_empty() || framed || redraws_whole(Resize { class, before, after })))
}
