//! 見えない親の中の子のウィンドウを SetWindowPos で動かし、大きさを変える規則と、並びの端へ置く規則。
//!
//! Windows 実機 (guest/qlieconf.golden) で測った決まり: WM_WINDOWPOSCHANGING (渡した値) の後、長方形が変わらなければそれで終わり。変われば
//! WM_NCCALCSIZE (wParam 1) と WM_WINDOWPOSCHANGED を送る。WM_NCCALCSIZE の三つの長方形と WINDOWPOS は親のクライアントの左上からの座標。
//! WM_WINDOWPOSCHANGED の既定の処理が WM_MOVE と WM_SIZE を送る。最後のエラーはどれも変えない。

use crate::end::End;
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::{Reply, state};
use super::super::family;
use super::super::place::moving::shift_steps;
use super::super::place::{MOVE_FLAGS, SWP_NOMOVE};
use super::super::seq::{self, Done, Send, Step};
use super::super::{Hwnd, Rect, Role};
use super::{Edge, placed};

/// WM_CHILDACTIVATE。
pub(in crate::win::user32) const WM_CHILDACTIVATE: u32 = 0x0022;
/// SetWindowPos の SWP_NOSIZE | SWP_NOMOVE (前に出す)。
const ACTIVATING_FLAGS: u32 = 0x0003;
/// HWND_BOTTOM。
const HWND_BOTTOM: u32 = 1;

/// SetWindowPos で、親 `parent` の子 `hwnd` を動かすか並べ替える。`request` は後ろの窓・x・y・cx・cy・旗。
///
/// # 契約
/// - 拒む: コントロール、見える子、位置か大きさが CW_USEDEFAULT か負、並びの変わる活性化つきの HWND_BOTTOM、[`super::reorder`] の拒む形なら `End`
/// - 後: SWP_NOZORDER | SWP_NOACTIVATE は渡した長方形へ動かす列を始める。SWP_NOSIZE | SWP_NOMOVE で HWND_BOTTOM は、もう下の端にいるので並びを変えず、WM_WINDOWPOSCHANGING と WM_CHILDACTIVATE を送る。他は [`super::reorder`]。どれも TRUE で、最後のエラーは変えない @test(sake::guests qlieconf::the_default_host_matches_windows) @test(sake::guests ownedtool::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hwnd, [u32; 6]) -> Result<Reply, End>)]
pub(in crate::win::user32) fn set_pos(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, parent: Hwnd, request: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let [after, x, y, cx, cy, flags] = request;
    let given = [x, y, cx, cy].map(u32::cast_signed);
    if !matches!((after, flags), (_, MOVE_FLAGS) | (HWND_BOTTOM, ACTIVATING_FLAGS)) {
        return super::reorder(ctx, hwnd, parent, request);
    }
    let user = ctx.dll();
    if user.window(hwnd.0).ok_or(state("動かす子が無い"))?.role != Role::Guest {
        return Err(unsupported(API, User32Case::ChildWindowPos));
    }
    if family::shown(user, hwnd) {
        return Err(unsupported(API, User32Case::ChildInShownParent));
    }
    let above = user.window(parent.0).ok_or(state("子の親が無い"))?;
    let steps = if flags == ACTIVATING_FLAGS {
        if super::end_of(&above.children, Edge::Bottom) != Some(hwnd) {
            return Err(unsupported(API, User32Case::ChildWindowPos));
        }
        vec![super::bottom_asked(hwnd, given), Step::Send(Send::values(hwnd, WM_CHILDACTIVATE, 0, 0))]
    } else {
        let target = placed((above.client.left, above.client.top), [x, y, cx, cy]).map_err(|case| unsupported(API, case))?;
        moving(ctx, hwnd, given, flags, target)?
    };
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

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
    moving(ctx, hwnd, [0, 0, width, height], MOVE_FLAGS | SWP_NOMOVE, target)
}

/// 見えない子 `hwnd` を長方形 `target` (画面の座標) に置く段。`given` は渡した位置と大きさ、`flags` は渡した旗。
///
/// # 契約
/// - 拒む: 子が無ければ内部の不変条件の違反
/// - 後: 移す先を覚え、[`shift_steps`] の段 @test(sake::guests qlieconf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 長方形と旗はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [i32; 4], u32, Rect) -> Result<Vec<Step>, End>)]
fn moving(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, given: [i32; 4], flags: u32, target: Rect) -> Result<Vec<Step>, End> {
    ctx.dll().window(hwnd.0).ok_or(state("動かす子が無い"))?;
    ctx.dll_mut().placing.insert(hwnd, target);
    Ok(shift_steps(hwnd, given, flags).to_vec())
}
