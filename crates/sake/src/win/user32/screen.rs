//! 動画を映すウィンドウ (クラス VideoRenderer)。
//!
//! Windows の quartz は、映す先のウィンドウの子として、自分のスレッドに枠の無いウィンドウを作り、再生する間そこへ絵を
//! 描く。壊すときに親の活性とフォーカスが一度映すウィンドウへ移って戻る (Windows 実機 guest/mcivideo.golden)。

use std::rc::Rc;

use kome::ThreadId;
use sake_mpeg1::Frame;

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::{Reply, state};

use super::control::SystemClass;
use super::dialog::{Shape, insert};
use super::input::{SWP_ZORDER, SWP_ZORDER_CHANGED, WM_ACTIVATE, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use super::{Family, Hwnd, Rect, Role, User, child};

const API: &str = "mciSendCommandA";

/// 映すウィンドウの様式: WS_CHILD | WS_VISIBLE (Windows 実機 guest/mcivideo.golden)。
const STYLE: u32 = 0x5000_0000;

/// 親のウィンドウの前に並ぶ、そのスレッドの IME の既定のウィンドウ (クラス IME) の番号。ウィンドウの表には入れない。奇数なので
/// [`super::User::take_hwnd`] の作る番号とは重ならない。
const DEFAULT_IME: u32 = 0x0001_0003;

/// ウィンドウ `target` のクライアントの大きさ。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ `None`
/// - 後: クライアントの幅と高さ @test(sake::guests mcivideo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (読むだけ)
#[flux_rs::spec(fn(&User, Hwnd) -> Option<(u32, u32)>)]
pub(in crate::win) fn client_size(user: &User, target: Hwnd) -> Option<(u32, u32)> {
    user.window(target.0).map(|window| window.client.size())
}

/// `target` のクライアントを覆う映すウィンドウを、スレッド `owner` のウィンドウとして作る。
///
/// # 契約
/// - 拒む: `target` が無ければ内部の不変条件の違反、ウィンドウの番号が尽きれば `Limit`
/// - 後: `target` の子の並びの終わりに、見える様式のウィンドウが一つ増え、メッセージは送られない @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — クラスを登録した後で番号が尽きる
pub(in crate::win) fn open(ctx: &mut Ctx<'_, '_, User>, owner: ThreadId, target: Hwnd) -> Result<Hwnd, End> {
    let area = ctx.dll().window(target.0).ok_or(state("映す先のウィンドウが無い"))?.client;
    let shape = Shape {
        class: SystemClass::Screen, style: STYLE, ex_style: 0, window: area, client: area, text: Vec::new(),
        family: Family::Child { parent: target, id: 0 }, role: Role::Screen,
    };
    let hwnd = insert(ctx, 0, shape)?;
    ctx.dll_mut().windows.get_mut(&hwnd).ok_or(state("作ったウィンドウが無い"))?.thread = owner;
    Ok(hwnd)
}

/// 映すウィンドウに絵 `picture` を描いてホストへ見せる。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: ウィンドウの面が絵の画素 (絵の大きさはウィンドウのクライアントの大きさ) で、画面に見えていればホストへ見せた @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
pub(in crate::win) fn show(ctx: &mut Ctx<'_, '_, User>, screen: Hwnd, picture: &Rc<Frame>) -> Result<(), End> {
    let (user, _, env) = ctx.parts();
    let window = user.windows.get_mut(&screen).ok_or(state("映すウィンドウが無い"))?;
    window.surface = picture.bgrx().into_flattened();
    window.drawn = true;
    if super::family::shown(user, screen) {
        super::paint::present(user, env, screen);
    }
    Ok(())
}

/// 映す先のウィンドウの置かれ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Standing {
    /// 親 (子でないウィンドウ)。
    parent: Hwnd,
    /// 親が見えている。
    open: bool,
    /// 映す先の様式が見える (WS_VISIBLE)。
    visible: bool,
    /// 映す先の長方形 (画面の座標)。
    rect: Rect,
    /// 親のクライアントの左上からの位置と大きさ。
    place: [i32; 4],
}

/// 映す先のウィンドウ `target` の置かれ方。
///
/// # 契約
/// - 拒む: 呼んだスレッドのでないウィンドウ、親の無いウィンドウ、子の子のウィンドウ (Windows で測っていない) なら `End`。ウィンドウか親が無ければ内部の不変条件の違反
/// - 後: 親と見え方と長方形 @test(sake::guests mcivideo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd) -> Result<Standing, End>)]
fn standing(ctx: &Ctx<'_, '_, User>, target: Hwnd) -> Result<Standing, End> {
    let user = ctx.dll();
    let window = user.window(target.0).ok_or(state("映す先のウィンドウが無い"))?;
    if window.thread != ctx.thread() {
        return Err(unsupported(API, User32Case::OtherThreadsWindow));
    }
    let Family::Child { parent, .. } = window.family else { return Err(unsupported(API, User32Case::MovieInTopWindow)) };
    if !super::family::listed(user.window(parent.0).ok_or(state("子の親が無い"))?.family) {
        return Err(unsupported(API, User32Case::ChildOfChild));
    }
    let corner = super::family::relative(user, window.family, window.window).ok_or(state("子の親が無い"))?;
    let [_, _, width, height] = seq::position(window.window);
    Ok(Standing { parent, open: super::family::shown(user, parent), visible: window.visible, rect: window.window, place: [corner.x, corner.y, width, height] })
}

/// 映す先の親が見えていることを確かめる。
///
/// 見えない親の中の映す先を MCI_PLAY が見せると、Windows 実機 (808) では他のアプリから前面が移り、子と親の間で活性とフォーカスが動く。
/// 前面をどのアプリが持つかで変わるその順は扱わない。
///
/// # 契約
/// - 拒む: 親が見えなければ `End`
/// - 後: 親が見えている @test(sake::guests mcivideo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(bool) -> Result<(), End>)]
fn in_shown_parent(open: bool) -> Result<(), End> {
    if open { Ok(()) } else { Err(unsupported(API, User32Case::MovieInHiddenParent)) }
}

/// 段を送り終えたら、最後のエラーを 0 にして MCI の成功を答える。
///
/// # 契約
/// - 拒む: 列を始められなければ `End`
/// - 後: 段を送り、最後のエラーが 0 で、答えが 0 @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
fn succeed(ctx: &mut Ctx<'_, '_, User>, mut steps: Vec<Step>) -> Result<Reply, End> {
    steps.push(Step::Succeed);
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// 映すウィンドウを上に作った映す先のウィンドウを隠し、MCI の成功を答える。
///
/// # 契約
/// - 拒む: [`standing`] の拒むもの、見えない親の中の見える映す先なら `End`
/// - 後: 隠れた映す先には何も送らない。見える映す先は、WM_ERASEBKGND と [`child::conceal_steps`] の列で隠す。最後のエラーは 0 で 0 @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<Reply, End>)]
pub(in crate::win) fn hide_target(ctx: &mut Ctx<'_, '_, User>, target: Hwnd) -> Result<Reply, End> {
    let Standing { parent, open, visible, rect, place } = standing(ctx, target)?;
    let mut steps = Vec::new();
    if visible {
        in_shown_parent(open)?;
        steps.push(child::erase(target));
        steps.extend(child::conceal_steps(target, parent, rect, place));
    }
    succeed(ctx, steps)
}

/// 映す先のウィンドウを見せ、MCI の成功を答える。
///
/// # 契約
/// - 拒む: [`standing`] の拒むもの、見えない親なら `End`
/// - 後: 見える映す先には何も送らない。隠れた映す先は、 [`child::reveal_steps`] の列で見せる。最後のエラーは 0 で 0 @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<Reply, End>)]
pub(in crate::win) fn show_target(ctx: &mut Ctx<'_, '_, User>, target: Hwnd) -> Result<Reply, End> {
    let Standing { parent, open, visible, rect, place } = standing(ctx, target)?;
    in_shown_parent(open)?;
    let steps = if visible { Vec::new() } else { child::reveal_steps(target, parent, rect, place) };
    succeed(ctx, steps)
}

/// 映すウィンドウ `screen` を壊し、MCI の成功を答える。
///
/// # 契約
/// - 拒む: [`standing`] の拒むもの、見えない親、隠れた映す先、親が前面で活性でフォーカスを持つのでないとき (Windows で測っていない) なら `End`。映すウィンドウが無ければ内部の不変条件の違反
/// - 後: 映すウィンドウが家族から外れる。映す先へ WM_ERASEBKGND、親へ [`handover`] の段を送り、親の活性とフォーカスは元に戻る。最後のエラーは 0 で 0 @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 映すウィンドウを外した後で列を始める途中で止まる
/// - 順序: 映すウィンドウを外してから送る
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hwnd) -> Result<Reply, End>)]
pub(in crate::win) fn close(ctx: &mut Ctx<'_, '_, User>, target: Hwnd, screen: Hwnd) -> Result<Reply, End> {
    let Standing { parent, open, visible, rect, .. } = standing(ctx, target)?;
    let (desktop, thread) = (&ctx.dll().desktop, ctx.thread());
    let focused = ctx.dll().queues.get(&thread).and_then(|queue| queue.focus) == Some(parent);
    let active = desktop.focused && !desktop.behind && desktop.active == Some(parent) && focused;
    in_shown_parent(open)?;
    if !(visible && active) {
        return Err(unsupported(API, User32Case::MovieClosedElsewhere));
    }
    let owner = ctx.dll().window(screen.0).ok_or(state("映すウィンドウが無い"))?.thread;
    let owner = ctx.core().threads.get(&owner).map(|entry| entry.id).ok_or(state("スレッドの状態が無い"))?;
    ctx.dll_mut().forget(screen).ok_or(state("映すウィンドウが無い"))?;
    let mut steps = vec![Step::Effect(Effect::Uncover { hwnd: target, rect }), child::erase(target)];
    steps.extend(handover(parent, screen, owner));
    succeed(ctx, steps)
}

/// 壊す映すウィンドウ `screen` (スレッドの番号 `owner`) へ親 `parent` の活性が一度移り、戻る段 (Windows 実機
/// guest/mcivideo.golden の close)。
///
/// # 契約
/// - 後: 親へ WM_NCACTIVATE (0)・WM_ACTIVATE (0)・WM_ACTIVATEAPP (0)・WM_KILLFOCUS・WM_IME_SETCONTEXT (0)・IME のウィンドウの後ろの WM_WINDOWPOSCHANGING と WM_WINDOWPOSCHANGED・WM_ACTIVATEAPP (1)・WM_NCACTIVATE (1)・WM_ACTIVATE (1)・WM_IME_SETCONTEXT (1)・WM_SETFOCUS。相手のウィンドウはどれも `screen` @test(sake::guests mcivideo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, Hwnd, u32) -> Vec<Step>)]
fn handover(parent: Hwnd, screen: Hwnd, owner: u32) -> Vec<Step> {
    let values = |message, wparam, lparam| Step::Send(Send::values(parent, message, wparam, lparam));
    let pos = |message, lparam| Step::Send(Send { hwnd: parent, message, wparam: Param::Value(0), lparam, check: Check::Nothing });
    vec![
        Step::Effect(Effect::Partner(Some(screen))),
        Step::Effect(Effect::Deactivate),
        Step::Send(Send { hwnd: parent, message: WM_NCACTIVATE, wparam: Param::Value(0), lparam: Param::Value(screen.0), check: Check::ZeroUnsupported(User32Case::NcActivateRefused) }),
        values(WM_ACTIVATE, 0, screen.0),
        values(WM_ACTIVATEAPP, 0, owner),
        Step::Unfocus,
        pos(WM_WINDOWPOSCHANGING, Param::Pos(WindowPos { hwnd: parent, after: DEFAULT_IME, rect: [0; 4], flags: SWP_ZORDER })),
        Step::Effect(Effect::Activate(parent)),
        pos(WM_WINDOWPOSCHANGED, Param::Placed { hwnd: parent, after: DEFAULT_IME, flags: SWP_ZORDER_CHANGED }),
        values(WM_ACTIVATEAPP, 1, 0),
        values(WM_NCACTIVATE, 1, screen.0),
        values(WM_ACTIVATE, 1, screen.0),
        Step::FocusIfNone(parent),
        Step::Effect(Effect::Partner(None)),
    ]
}
