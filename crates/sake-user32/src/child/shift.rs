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
use sake_gdi32::regions::{Mode, combine_scanline};
use sake_gdi32::surface::Region;
use sake::win::state;
use super::super::family;
use super::super::grow::area;
use super::super::place::{MOVE_FLAGS, SWP_NOMOVE, asking};
use super::super::seq::{self, Step};
use super::super::{Hwnd, Rect};

pub(crate) mod shown;

/// WM_CHILDACTIVATE。
pub(crate) const WM_CHILDACTIVATE: u32 = 0x0022;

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
pub(super) fn moving(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, given: [i32; 4], flags: u32, target: Rect) -> Vec<Step> {
    ctx.dll_mut().placing.insert(hwnd, target);
    vec![asking(hwnd, given, flags)]
}

/// 領域 `span` が、`siblings` の `hwnd` でない見える窓に重なるか。
///
/// # 契約
/// - 後: 重なる見える兄弟があれば真 @test(sake::guests movetree::the_default_host_matches_windows)
fn overlaps_sibling(user: &User, siblings: &[Hwnd], hwnd: Hwnd, span: &Region) -> bool {
    for child in siblings {
        if *child != hwnd && user.window(child.0).is_some_and(|window| window.visible() && !span.intersect(area(window.window)).is_empty()) {
            return true;
        }
    }
    false
}

/// 見える子 `hwnd` を `target` (画面の座標) に置くと測った形か。
///
/// # 契約
/// - 拒む: 大きさのある子で、前か後の長方形が見える兄弟に重なるか、左上と大きさの両方を替えて、今の長方形のうち `target` の外が親のクライアントに重なるなら `ShrinkShownChild`。子でなければ `ChildInShownParent`
/// - 後: 大きさの無い子か、大きさか左上の片方を替える形か、子を広げて今の長方形を覆う形なら `Ok(())` @test(sake::guests movetree::the_default_host_matches_windows) @test(sake::guests formstay::the_default_host_matches_windows) @test(sake::guests rebarshow6::the_default_host_matches_windows)
pub(crate) fn covers_old(user: &User, hwnd: Hwnd, target: Rect) -> Result<(), User32Case> {
    let window = user.window(hwnd.0).ok_or(User32Case::ChildInShownParent)?;
    let family::Family::Child { parent, .. } = window.family else { return Err(User32Case::ChildInShownParent) };
    let above = user.window(parent.0).ok_or(User32Case::ChildInShownParent)?;
    let now = window.window;
    // 大きさの無い子は何も覆っていないので、どこへ置いても新しく見えるものは無い。
    if now.right <= now.left || now.bottom <= now.top {
        return Ok(());
    }
    let span = combine_scanline(&[area(now)], &[area(target)], Mode::Or);
    let crowded = overlaps_sibling(user, &above.children, hwnd, &span);
    let both = (now.left, now.top) != (target.left, target.top) && now.size() != target.size();
    let left = combine_scanline(&[area(now)], &[area(target)], Mode::Diff);
    if crowded || both && !left.intersect(area(above.client())).is_empty() {
        return Err(User32Case::ShrinkShownChild);
    }
    Ok(())
}
