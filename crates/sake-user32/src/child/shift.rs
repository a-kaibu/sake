//! 子のウィンドウを SetWindowPos で動かし、大きさを変える規則と、並びの端へ置く規則。
//!
//! Windows 実機 (guest/qlieconf.golden) で測った決まり: WM_WINDOWPOSCHANGING (渡した値) の後、長方形が変わらなければそれで終わり。変われば
//! WM_NCCALCSIZE (wParam 1) と WM_WINDOWPOSCHANGED を送る。WM_NCCALCSIZE の三つの長方形と WINDOWPOS は親のクライアントの左上からの座標。
//! WM_WINDOWPOSCHANGED の既定の処理が WM_MOVE と WM_SIZE を送る。最後のエラーはどれも変えない。

use sake_user32_core::shapes::heightened;
use sake::end::End;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake_gdi32::surface::Region;
use sake::win::state;
use sake_num::{Absent, OrAbsent};
use super::super::family;
use super::super::grow::area;
use super::super::place::{MOVE_FLAGS, SWP_NOMOVE, asking};
use super::super::seq::{self, Step};
use super::super::{Hwnd, Rect, Window};
use sake_user32_core::order::{self, Crossing, Reach};

pub(crate) mod shown;

/// WM_CHILDACTIVATE。
pub(crate) use sake_user32_core::wm::WM_CHILDACTIVATE;

/// 見えない子 `hwnd` を、左上を変えずに高さ `height` にする段 (コンボボックスが自分の高さを決める)。
///
/// # 契約
/// - 拒む: 子が無ければ内部の不変条件の違反
/// - 後: 移す先を覚え、SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE の SetWindowPos と同じ段 @test(sake::guests qlieconf::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, i32) -> Result<Vec<Step>, End>)]
pub(crate) fn heighten(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, height: i32) -> Result<Vec<Step>, End> {
    let rect = ctx.dll().window(hwnd.0).ok_or(state("高さを変える子が無い"))?.window;
    let [_, _, width, _] = seq::position(rect);
    let target = heightened(rect, height);
    Ok(moving(ctx, hwnd, [0, 0, width, height], MOVE_FLAGS | SWP_NOMOVE, target))
}

/// 見えない子 `hwnd` を長方形 `target` (画面の座標) に置く段。`given` は渡した位置と大きさ、`flags` は渡した旗。
///
/// # 契約
/// - 後: 移す先を覚え、[`asking`] の段 @test(sake::guests qlieconf::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [i32; 4], u32, Rect) -> Vec<Step>)]
pub(crate) fn moving(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, given: [i32; 4], flags: u32, target: Rect) -> Vec<Step> {
    ctx.dll_mut().placing.insert(hwnd, target);
    vec![asking(hwnd, given, flags)]
}

/// 様式 WS_CLIPSIBLINGS。
const WS_CLIPSIBLINGS: u32 = 0x0400_0000;

/// 領域 `span` が、`siblings` の `hwnd` でない見える窓に重なるか。
///
/// # 契約
/// - 後: 重なる見える兄弟があれば真 @test(sake::guests movetree::the_default_host_matches_windows) @test(sake::guests movefocus::the_default_host_matches_windows)
fn overlaps_sibling(user: &User, siblings: &[Hwnd], hwnd: Hwnd, span: &Region) -> bool {
    for child in siblings {
        if *child != hwnd && user.window(child.0).is_some_and(|window| window.visible() && !span.intersect(area(window.window)).is_empty()) {
            return true;
        }
    }
    false
}

/// 子と、その親。
struct Placed<'a> {
    window: &'a Window,
    parent: Hwnd,
    above: &'a Window,
}

/// 子 `hwnd` とその親。
///
/// # 契約
/// - 拒む: ウィンドウが無いか子でなければ `ChildInShownParent`
fn placed(user: &User, hwnd: Hwnd) -> Result<Placed<'_>, User32Case> {
    let window = user.window(hwnd.0).ok_or(User32Case::ChildInShownParent)?;
    let family::Family::Child { parent, .. } = window.family else { return Err(User32Case::ChildInShownParent) };
    let above = user.window(parent.0).ok_or(User32Case::ChildInShownParent)?;
    Ok(Placed { window, parent, above })
}

/// 見える子 `hwnd` を `target` (画面の座標) に置くと重なる見える兄弟と、その扱い。
///
/// # 契約
/// - 拒む: [`order::crossing`] の測っていない重なりは `ShrinkShownChild`。子でなければ `ChildInShownParent`
/// - 後: 重なる兄弟を並びの順に @test(sake::guests movefocus::the_default_host_matches_windows)
pub(crate) fn crossed(user: &User, hwnd: Hwnd, target: Rect) -> Result<Vec<(Hwnd, Reach)>, User32Case> {
    let Placed { window, parent, above } = placed(user, hwnd)?;
    let covered = Region::rect(area(target));
    let mut higher = true;
    let mut crossed = Vec::new();
    for child in &above.children {
        if *child == hwnd {
            higher = false;
            continue;
        }
        let Some(sibling) = user.window(child.0).filter(|sibling| sibling.visible() && !covered.intersect(area(sibling.window)).is_empty()) else { continue };
        let at = Crossing {
            above: higher,
            moved_clips: window.style & WS_CLIPSIBLINGS != 0,
            sibling_clips: sibling.style & WS_CLIPSIBLINGS != 0,
            parent_clips: crate::child::clips_children(user, parent),
        };
        crossed.push((*child, order::crossing(at).ok_or(User32Case::ShrinkShownChild)?));
    }
    Ok(crossed)
}

/// 見える子 `hwnd` を `target` (画面の座標) に置くと測った形か。
///
/// # 契約
/// - 拒む: 大きさのある子で、前の長方形が子の切り抜く上の兄弟か親の切り抜く兄弟に重なるか、大きさを変えずに兄弟に重ねるか、[`crossed`] の拒む重なりなら `ShrinkShownChild`。子でなければ `ChildInShownParent`
/// - 後: 他は `Ok(())` @test(sake::guests movefocus::the_default_host_matches_windows) @test(sake::guests movetree::the_default_host_matches_windows) @test(sake::guests formstay::the_default_host_matches_windows) @test(sake::guests rebarshow6::the_default_host_matches_windows)
pub(crate) fn covers_old(user: &User, hwnd: Hwnd, target: Rect) -> Result<(), User32Case> {
    let Placed { window, parent, above } = placed(user, hwnd)?;
    let now = window.window;
    // 大きさの無い子は何も覆っていないので、どこへ置いても新しく見えるものは無い。
    if now.right <= now.left || now.bottom <= now.top {
        return Ok(());
    }
    // 兄弟の下から外へ出るときは、現れた所を兄弟も描き直す (guest/movefocus.golden の under・over)。測ったのは、親にも子にも
    // 切り抜きの様式が無い形。
    // 子が自分で切り抜くのは上の兄弟だけで、下の兄弟の上から出る形は測った (guest/movefocus.golden の onto.over.both)。
    let higher = above.children.split(|child| *child == hwnd).next().absent(Absent::NotFound, &[]);
    let clipped: &[Hwnd] = if crate::child::clips_children(user, parent) {
        &above.children
    } else if window.style & WS_CLIPSIBLINGS != 0 {
        higher
    } else {
        &[]
    };
    let leaving = overlaps_sibling(user, clipped, hwnd, &Region::rect(area(now)));
    // 重なりに入るのは、大きくする形を測った (guest/movefocus.golden の onto)。
    let entering = crossed(user, hwnd, target)?;
    if leaving || !entering.is_empty() && now.size() == target.size() {
        return Err(User32Case::ShrinkShownChild);
    }
    Ok(())
}
