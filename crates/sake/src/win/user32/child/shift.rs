//! 子のウィンドウを SetWindowPos で動かし、大きさを変える規則と、並びの端へ置く規則。
//!
//! Windows 実機 (guest/qlieconf.golden) で測った決まり: WM_WINDOWPOSCHANGING (渡した値) の後、長方形が変わらなければそれで終わり。変われば
//! WM_NCCALCSIZE (wParam 1) と WM_WINDOWPOSCHANGED を送る。WM_NCCALCSIZE の三つの長方形と WINDOWPOS は親のクライアントの左上からの座標。
//! WM_WINDOWPOSCHANGED の既定の処理が WM_MOVE と WM_SIZE を送る。最後のエラーはどれも変えない。

use crate::end::End;
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::gdi32::regions::{Mode, combine_scanline};
use crate::win::{Reply, state};
use super::super::family;
use super::super::grow::area;
use super::super::place::{HWND_TOP, MOVE_FLAGS, SHOW_QUIET, SWP_NOMOVE, SWP_NOREDRAW, asking};
use super::super::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::super::seq::{self, Done, Effect, Send, Step};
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
/// - 拒む: コントロール、活性化つきの HWND_BOTTOM の見える子、位置か大きさが CW_USEDEFAULT か負、並びの変わる活性化つきの HWND_BOTTOM、[`super::reorder`] の拒む形なら `End`
/// - 後: SWP_NOZORDER | SWP_NOACTIVATE は渡した長方形へ動かす列を始める。HWND_TOP と [`SHOW_QUIET`] は [`show_quiet`]。SWP_NOSIZE | SWP_NOMOVE で HWND_BOTTOM は、もう下の端にいるので並びを変えず、WM_WINDOWPOSCHANGING と WM_CHILDACTIVATE を送る。他は [`super::reorder`]。どれも TRUE で、最後のエラーは変えない @test(sake::guests qlieconf::the_default_host_matches_windows) @test(sake::guests ownedtool::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hwnd, [u32; 6]) -> Result<Reply, End>)]
pub(in crate::win::user32) fn set_pos(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, parent: Hwnd, request: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let [after, x, y, cx, cy, flags] = request;
    let given = [x, y, cx, cy].map(u32::cast_signed);
    if (after, flags) == (HWND_TOP, SHOW_QUIET) {
        return show_quiet(ctx, hwnd, parent, given);
    }
    if !matches!((after, flags), (_, MOVE_FLAGS) | (HWND_BOTTOM, ACTIVATING_FLAGS)) {
        return super::reorder(ctx, hwnd, parent, request);
    }
    let user = ctx.dll();
    if user.window(hwnd.0).ok_or(state("動かす子が無い"))?.role != Role::Guest {
        return Err(unsupported(API, User32Case::ChildWindowPos));
    }
    if flags == ACTIVATING_FLAGS && family::shown(user, hwnd) {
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
        moving(ctx, hwnd, given, flags, target)
    };
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// MoveWindow で、親 `parent` の隠れた子 `hwnd` を `given` (親のクライアントの左上からの左、上と、負でない幅、高さ) へ旗 `flags` で動かす。
///
/// # 契約
/// - 拒む: コントロールか、位置が CW_USEDEFAULT なら `End`。親が無ければ内部の不変条件の違反
/// - 後: 動かす列を始めて TRUE。最後のエラーは変えない @test(sake::guests childmove::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hwnd, [i32; 4], u32) -> Result<Reply, End>)]
pub(in crate::win::user32) fn move_hidden(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, parent: Hwnd, given: [i32; 4], flags: u32) -> Result<Reply, End> {
    const API: &str = "MoveWindow";
    let user = ctx.dll();
    if user.window(hwnd.0).ok_or(state("動かす子が無い"))?.role != Role::Guest {
        return Err(unsupported(API, User32Case::ChildWindowPos));
    }
    let above = user.window(parent.0).ok_or(state("子の親が無い"))?.client;
    let target = placed((above.left, above.top), given.map(i32::cast_unsigned)).map_err(|case| unsupported(API, case))?;
    let steps = moving(ctx, hwnd, given, flags, target);
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// 見えない親の子を [`SHOW_QUIET`] で見せた WM_WINDOWPOSCHANGED の旗 (SWP_NOREDRAW・SWP_NOCLIENTSIZE・SWP_NOCLIENTMOVE を足す。guest/formmenu.golden)。
const SHOWN_HIDDEN: u32 = SHOW_QUIET | SWP_NOREDRAW | super::PLACED_FLAGS;

/// 見えない親 `parent` の子 `hwnd` を、位置と大きさを変えずに見せる SetWindowPos (旗 [`SHOW_QUIET`])。`given` は渡した
/// x・y・cx・cy (使わない値も WM_WINDOWPOSCHANGING に写る)。
///
/// # 契約
/// - 拒む: コントロールか、見える親なら `End`。親が無ければ内部の不変条件の違反
/// - 後: 渡した値の WM_WINDOWPOSCHANGING を送り、もう WS_VISIBLE ならそれで終え、他は WS_VISIBLE を立てて、親のクライアントの左上からの位置の WM_WINDOWPOSCHANGED (旗 [`SHOWN_HIDDEN`]) を送って TRUE を返す列を始める (WM_SHOWWINDOW は送らない)。最後のエラーは変えない @test(sake::guests formmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hwnd, [i32; 4]) -> Result<Reply, End>)]
fn show_quiet(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, parent: Hwnd, given: [i32; 4]) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let user = ctx.dll();
    let window = user.window(hwnd.0).ok_or(state("見せる子が無い"))?;
    if window.role != Role::Guest {
        return Err(unsupported(API, User32Case::ChildWindowPos));
    }
    if family::shown(user, parent) {
        return Err(unsupported(API, User32Case::ChildInShownParent));
    }
    let mut steps = vec![super::placing(hwnd, WM_WINDOWPOSCHANGING, given, SHOW_QUIET)];
    if !window.visible {
        let spot = super::spot(user, hwnd)?;
        steps.push(Step::Effect(Effect::ShowChild(hwnd)));
        steps.push(super::placing(hwnd, WM_WINDOWPOSCHANGED, spot.place, SHOWN_HIDDEN));
    }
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
fn moving(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, given: [i32; 4], flags: u32, target: Rect) -> Vec<Step> {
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
#[flux_rs::spec(fn(&User, Hwnd, Rect) -> Result<(), User32Case>)]
pub(in crate::win::user32) fn covers_old(user: &User, hwnd: Hwnd, target: Rect) -> Result<(), User32Case> {
    let window = user.window(hwnd.0).ok_or(User32Case::ChildInShownParent)?;
    let family::Family::Child { parent, .. } = window.family else { return Err(User32Case::ChildInShownParent) };
    let above = user.window(parent.0).ok_or(User32Case::ChildInShownParent)?;
    let alone = above.children.iter().all(|child| *child == hwnd || user.window(child.0).is_none_or(|child| !child.visible));
    let now = window.window;
    let left = combine_scanline(&[area(now)], &[area(target)], Mode::Diff);
    if (now.left, now.top) != (target.left, target.top) || !alone || !left.intersect(area(above.client)).is_empty() {
        return Err(User32Case::ShrinkShownChild);
    }
    Ok(())
}
