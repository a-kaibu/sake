//! 子のウィンドウを SetWindowPos で動かし、大きさを変える規則と、並びの端へ置く規則。
//!
//! Windows 実機 (guest/qlieconf.golden) で測った決まり: WM_WINDOWPOSCHANGING (渡した値) の後、長方形が変わらなければそれで終わり。変われば
//! WM_NCCALCSIZE (wParam 1) と WM_WINDOWPOSCHANGED を送る。WM_NCCALCSIZE の三つの長方形と WINDOWPOS は親のクライアントの左上からの座標。
//! WM_WINDOWPOSCHANGED の既定の処理が WM_MOVE と WM_SIZE を送る。最後のエラーはどれも変えない。

use crate::end::End;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::gdi32::regions::{Mode, combine_scanline};
use crate::win::state;
use super::super::family;
use super::super::grow::area;
use super::super::place::{MOVE_FLAGS, SWP_NOMOVE, asking};
use super::super::seq::{self, Step};
use super::super::{Hwnd, Rect};

/// WM_CHILDACTIVATE。
pub(in crate::win::user32) const WM_CHILDACTIVATE: u32 = 0x0022;

/// 見えない子 `hwnd` を、左上を変えずに高さ `height` にする段 (コンボボックスが自分の高さを決める)。
///
/// # 契約
/// - 拒む: 子が無ければ内部の不変条件の違反
/// - 後: 移す先を覚え、SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE の SetWindowPos と同じ段 @test(sake::guests qlieconf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 高さはどの値でも (足すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, i32) -> Result<Vec<Step>, End>)]
pub(in crate::win::user32) fn heighten(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, height: i32) -> Result<Vec<Step>, End> {
    let rect = ctx.dll().window(hwnd.0).ok_or(state("高さを変える子が無い"))?.window;
    let [_, _, width, _] = seq::position(rect);
    let target = Rect { bottom: rect.top.wrapping_add(height), ..rect };
    Ok(moving(ctx, hwnd, [0, 0, width, height], MOVE_FLAGS | SWP_NOMOVE, target))
}

/// 見えない子 `hwnd` を長方形 `target` (画面の座標) に置く段。`given` は渡した位置と大きさ、`flags` は渡した旗。
///
/// # 契約
/// - 拒む: なし
/// - 後: 移す先を覚え、[`asking`] の段 @test(sake::guests qlieconf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 長方形と旗はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [i32; 4], u32, Rect) -> Vec<Step>)]
pub(super) fn moving(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, given: [i32; 4], flags: u32, target: Rect) -> Vec<Step> {
    ctx.dll_mut().placing.insert(hwnd, target);
    vec![asking(hwnd, given, flags)]
}

/// 見える子 `hwnd` の大きさを変えて `target` (画面の座標) に置くと、親のクライアントに新しく見えるようになるものが無いか。
///
/// # 契約
/// - 拒む: 左上が動く、他に見える兄弟があるか、今の長方形のうち `target` の外が親のクライアントに重なるなら `ShrinkShownChild`。子でなければ `ChildInShownParent`
/// - 後: 親が先に縮んだときに子を縮めるか、子を広げる形なら `Ok(())` @test(sake::guests formstay::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルと座標はどの値でも (表を引いて比べるだけ)
pub(in crate::win::user32) fn covers_old(user: &User, hwnd: Hwnd, target: Rect) -> Result<(), User32Case> {
    let window = user.window(hwnd.0).ok_or(User32Case::ChildInShownParent)?;
    let family::Family::Child { parent, .. } = window.family else { return Err(User32Case::ChildInShownParent) };
    let above = user.window(parent.0).ok_or(User32Case::ChildInShownParent)?;
    let alone = above.children.iter().all(|child| *child == hwnd || user.window(child.0).is_none_or(|child| !child.visible()));
    let now = window.window;
    let left = combine_scanline(&[area(now)], &[area(target)], Mode::Diff);
    if (now.left, now.top) != (target.left, target.top) || !alone || !left.intersect(area(above.client())).is_empty() {
        return Err(User32Case::ShrinkShownChild);
    }
    Ok(())
}
