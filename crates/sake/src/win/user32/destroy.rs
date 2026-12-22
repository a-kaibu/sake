//! ウィンドウの破棄の順序 (DestroyWindow の WM_UAHDESTROYWINDOW・隠す・WM_DESTROY を親から子へ・WM_NCDESTROY を子から親へ)。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use super::api::{WM_DESTROY, WM_NCDESTROY, WM_UAHDESTROYWINDOW, send, window_or_fail};
use kome::ThreadId;
use super::{Hwnd, Life, Rect};
use crate::win::error::WinError;
use crate::end::End;
use crate::win::api::{FALSE, unsupported};
use crate::win::callback::{Arg, DestroyStep, Then};
use crate::win::{Reply, state};

/// ウィンドウを壊し始める (WM_DESTROY を送る)。壊し終えたら `done` を返す。
///
/// # 契約
/// - 拒む: 作成か破棄の途中のウィンドウなら `End`
/// - 後: 無ければ ERROR_INVALID_WINDOW_HANDLE、別のスレッドのなら ERROR_ACCESS_DENIED で FALSE。見えないダイアログの中の知らせない子の
///   コントロール ([`super::control::remove::removable`]) は何も送らず最後のエラーも変えずに忘れて `done`。他は破棄の途中にして最後のエラーを 0 にし、WM_UAHDESTROYWINDOW を送る @test(sake::guests createerr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる。破棄の途中にした後で最後のエラーを書くか、手続きが無いと分かる (内部の不変条件の違反)
/// - 順序: 破棄の途中にし、最後のエラーを 0 にしてから WM_UAHDESTROYWINDOW を送る
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32) -> Result<Reply, End>)]
pub(super) fn begin_destroy(ctx: &mut Ctx<'_, '_, User>, hwnd: u32, done: u32) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "DestroyWindow";
    let window = match window_or_fail(ctx, hwnd, FALSE)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    if window.thread != at.thread {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    match window.life {
        Life::Alive => {}
        Life::Creating | Life::Destroying | Life::DestroyedByOwner => return Err(unsupported(API, User32Case::DestroyDyingWindow)),
    }
    // 見えないダイアログの中の、知らせない子のコントロール (Windows 実機 guest/richedit.golden の destroy.edit)。
    if let Some(control) = super::control::own_control(ctx, Hwnd(hwnd))?
        && super::control::remove::removable(ctx.dll(), control)
    {
        super::control::remove::remove(ctx, control)?;
        return Ok(Reply::Return(done));
    }
    start_destroy(ctx, Hwnd(hwnd), Life::Destroying, done)
}

/// ウィンドウ `hwnd` を破棄の段 `life` にして、WM_UAHDESTROYWINDOW を送る。
///
/// # 契約
/// - 拒む: 送り先のウィンドウが無ければ内部の不変条件の違反
/// - 後: `hwnd` の寿命を `life` に、最後のエラーを 0 にして、WM_UAHDESTROYWINDOW を送る答え @test(sake::guests createerr::the_default_host_matches_windows) @test(sake::guests ownedwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 寿命を変えた後で最後のエラーを書く途中で止まるか、送り先が無いと分かる
/// - 順序: 寿命を変え、最後のエラーを 0 にしてから送る
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Life, u32) -> Result<Reply, End>)]
fn start_destroy(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, life: Life, done: u32) -> Result<Reply, End> {
    if let Some(window) = ctx.dll_mut().windows.get_mut(&hwnd) {
        window.life = life;
    }
    // 壊し始めると、WM_UAHDESTROYWINDOW の前に最後のエラーが 0 になる (Windows 実機 guest/createerr.golden・menuicon.golden・showframed.golden)。
    ctx.set_last_error(WinError::SUCCESS)?;
    send(ctx, hwnd, WM_UAHDESTROYWINDOW, Arg::Value(0), Arg::Value(0), Then::Destroy { hwnd, step: DestroyStep::UahDestroy, done })
}

/// # 契約
/// - 拒む: 破棄の途中のウィンドウが無ければ内部の不変条件の違反。隠す段の拒むもの
/// - 後: WM_UAHDESTROYWINDOW の後、見えるか活性なら隠す列を始め、他は [`destroy_hidden`] へ進む。WM_DESTROY の後は WM_NCDESTROY を送り、その後でウィンドウを忘れて `done` を返すか、持ち主が壊したウィンドウなら持ち主の破棄へ戻る
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 隠す列を始める途中で止まる
/// - 順序: 隠す → 持たれるウィンドウの破棄 → WM_DESTROY → WM_NCDESTROY → 忘れる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Hwnd, DestroyStep, u32) -> Result<Reply, End>)]
pub(super) fn destroy_step(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, step: DestroyStep, done: u32) -> Result<Reply, End> {
    match step {
        DestroyStep::UahDestroy => {
            let steps = hide_steps(ctx, hwnd)?;
            if steps.is_empty() {
                return destroy_hidden(ctx, hwnd, done);
            }
            super::seq::run(ctx, thread, steps, super::seq::Done::Destroy { hwnd, done })
        }
        DestroyStep::Destroy => destroy_child(ctx, hwnd, 0, done),
        DestroyStep::ChildDestroy(index) => destroy_child(ctx, hwnd, index.saturating_add(1), done),
        DestroyStep::ChildNcDestroy => {
            let leaf = super::family::first_leaf(ctx.dll(), hwnd).ok_or(state("壊した子孫が無い"))?;
            let window = ctx.dll_mut().forget(leaf).ok_or(state("壊した子孫が無い"))?;
            super::needs::release_props(ctx, &window.props);
            nc_destroy_next(ctx, hwnd, done)
        }
        DestroyStep::NcDestroy => {
            let window = ctx.dll_mut().forget(hwnd).ok_or(state("破棄の途中のウィンドウが無い"))?;
            super::needs::release_props(ctx, &window.props);
            match (window.life, super::family::owner_of(window.family)) {
                (Life::DestroyedByOwner, Some(owner)) => destroy_hidden(ctx, owner, done),
                _ => Ok(Reply::Return(done)),
            }
        }
    }
}

/// 子孫の WM_DESTROY を親が先の順に送る (`index` 番目から)。送り終えたら子孫の WM_NCDESTROY へ移る (Windows: 親の WM_DESTROY の後で
/// 子孫の WM_DESTROY、子孫の WM_NCDESTROY を子が先の順に送ってから親の WM_NCDESTROY)。
///
/// # 契約
/// - 拒む: 送り先のウィンドウが無ければ内部の不変条件の違反
/// - 後: `index` 番目の子孫があれば破棄の途中にして WM_DESTROY を送り、無ければ [`nc_destroy_next`] @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 子を破棄の途中にした後で送り先が無いと分かる (内部の不変条件の違反)
///
/// 篩型で絞らない: 位置と値はどの値でも (範囲外の位置は子孫の終わり)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
fn destroy_child(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, index: u32, done: u32) -> Result<Reply, End> {
    let doomed = super::family::descendants(ctx.dll(), hwnd);
    let Some(child) = usize::try_from(index).ok().and_then(|at| doomed.get(at)).copied() else {
        return nc_destroy_next(ctx, hwnd, done);
    };
    if let Some(window) = ctx.dll_mut().windows.get_mut(&child) {
        window.life = Life::Destroying;
    }
    send(ctx, child, WM_DESTROY, Arg::Value(0), Arg::Value(0), Then::Destroy { hwnd, step: DestroyStep::ChildDestroy(index), done })
}

/// 子を持たない最初の子孫へ WM_NCDESTROY を送る。子孫が無ければ最後のエラーを 0 にして `hwnd` へ送る (Windows 実機
/// guest/ovlstatic.golden: WM_DESTROY の手続きが最後のエラーを 1234 にしても、壊すウィンドウの WM_NCDESTROY には 0 で入る)。
///
/// # 契約
/// - 拒む: 送り先のウィンドウが無ければ内部の不変条件の違反
/// - 後: 子孫があればその WM_NCDESTROY、無ければ最後のエラーを 0 にして `hwnd` の WM_NCDESTROY を送る答え @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests ovlstatic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 値はどの値でも (続きへ渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
fn nc_destroy_next(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, done: u32) -> Result<Reply, End> {
    let (target, step, clears) = nc_destroy_target(hwnd, super::family::first_leaf(ctx.dll(), hwnd));
    if clears {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    send(ctx, target, WM_NCDESTROY, Arg::Value(0), Arg::Value(0), Then::Destroy { hwnd, step, done })
}

/// 壊すウィンドウ `hwnd` の次の WM_NCDESTROY の送り先と続きと、送る前に最後のエラーを 0 にするか (`leaf` は子を持たない最初の子孫)。
///
/// # 契約
/// - 後: 子孫があればその子孫・`ChildNcDestroy`・偽、無ければ `hwnd`・`NcDestroy`・真 (Windows 実機 guest/ovlstatic.golden) @test(sake::guests ovlstatic::the_default_host_matches_windows) @kani(user_nc_destroy_target)
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, Option<Hwnd>) -> (Hwnd, DestroyStep, bool))]
pub(super) const fn nc_destroy_target(hwnd: Hwnd, leaf: Option<Hwnd>) -> (Hwnd, DestroyStep, bool) {
    match leaf {
        Some(leaf) => (leaf, DestroyStep::ChildNcDestroy, false),
        None => (hwnd, DestroyStep::NcDestroy, true),
    }
}

/// 見えるウィンドウ `hwnd` (長方形 `rect`) を隠す段: SWP_HIDEWINDOW の WM_WINDOWPOSCHANGING・隠す・WM_WINDOWPOSCHANGED
/// (Windows 実機の DestroyWindow と SetWindowPos の SWP_HIDEWINDOW、guest/showagain.golden・guest/swphide.golden)。
///
/// # 契約
/// - 後: WM_WINDOWPOSCHANGING (位置 0、旗 0x97)・隠す・WM_WINDOWPOSCHANGED (今の位置と大きさ、旗 0x20001897) の 3 段 @test(sake::guests swphide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長方形はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, Rect) -> [super::seq::Step; 3])]
pub(super) fn hiding_steps(hwnd: Hwnd, rect: Rect) -> [super::seq::Step; 3] {
    use super::seq::{Check, Effect, Param, Send, Step, WindowPos};
    let size = [rect.left, rect.top, rect.right.wrapping_sub(rect.left), rect.bottom.wrapping_sub(rect.top)];
    let pos = |rect, flags| Param::Pos(WindowPos { hwnd, after: 0, rect, flags });
    let send = |message, lparam| Step::Send(Send { hwnd, message, wparam: Param::Value(0), lparam, check: Check::Nothing });
    [
        send(super::input::WM_WINDOWPOSCHANGING, pos([0; 4], SWP_HIDE)),
        Step::Effect(Effect::Hide(hwnd)),
        send(super::input::WM_WINDOWPOSCHANGED, pos(size, SWP_HIDDEN)),
    ]
}

/// SetWindowPos・DestroyWindow が隠すときの旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW)。
pub(super) const SWP_HIDE: u32 = 0x0097;
/// 隠した後の WM_WINDOWPOSCHANGED の旗 (Windows 実機)。
const SWP_HIDDEN: u32 = 0x2000_1897;

/// ウィンドウを壊す前に隠す段 (Windows 実機: 見えれば隠してから、活性なら非活性にする。隠れた活性のウィンドウは
/// 非活性にするだけ、guest/swphide.golden の destroy)。何もしなければ空。
///
/// # 契約
/// - 拒む: 同じプロセスに他に見えるウィンドウがあるときの活性のウィンドウなら `End`。ウィンドウが無ければ内部の不変条件の違反
/// - 後: 見えれば WM_WINDOWPOSCHANGING・隠す・WM_WINDOWPOSCHANGED の段。活性なら (隠れていても) 活性を外して、前面なら非活性化の段を、前面でなければフォーカスだけを外す段を足す。見えれば最後に並べ直しの段 @test(sake::guests swphide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
fn hide_steps(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Vec<super::seq::Step>, End> {
    use super::seq::{Effect, Step};
    const API: &str = "DestroyWindow";
    let window = ctx.dll().window(hwnd.0).ok_or(state("壊すウィンドウが無い"))?;
    let visible = window.visible;
    let mut steps = if visible { hiding_steps(hwnd, window.window).to_vec() } else { Vec::new() };
    if ctx.dll().desktop.active == Some(hwnd) {
        // 他のプロセスの見えるウィンドウは活性を受け継がず、無いときと同じ非活性化をする (Windows 実機 guest/fgchain.c)。
        let process = ctx.core().process;
        let mut visible_tops = Vec::new();
        for (other, entry) in &ctx.dll().windows {
            if *other != hwnd && super::family::listed(entry.family) && entry.visible {
                visible_tops.push(entry.thread);
            }
        }
        let mut others = false;
        for thread in visible_tops {
            others |= ctx.env().kernel.process_of(thread).map_err(End::from)? == process;
        }
        if others {
            return Err(unsupported(API, User32Case::DestroyActiveWithOthers));
        }
        let behind = ctx.dll().desktop.behind;
        ctx.dll_mut().desktop.active = None;
        ctx.dll_mut().desktop.behind = false;
        // 前面でない活性のウィンドウは、非活性化のメッセージを送らずにフォーカスだけを外す (Windows 実機 guest/showframed.golden)。
        if behind {
            steps.push(Step::DropFocus);
        } else {
            steps.extend(super::input::deactivation_steps(hwnd, super::input::OTHER_APP_THREAD));
        }
    }
    if visible {
        steps.push(Step::Effect(Effect::Arranged));
    }
    Ok(steps)
}

/// 隠したウィンドウの破棄を続ける: 持たれるウィンドウがあれば先に壊し (壊し終えるとここへ戻る)、無ければ WM_DESTROY を送る。
///
/// # 契約
/// - 拒む: 持たれるウィンドウが二つ以上か、見えるか、ポップアップか、作成か破棄の途中なら `End`。ウィンドウが無ければ内部の不変条件の違反
/// - 後: 持たれるウィンドウがあれば `DestroyedByOwner` にして WM_UAHDESTROYWINDOW を送る答え、無ければ WM_DESTROY を送り、戻れば WM_NCDESTROY へ続ける答え (Windows 実機 guest/ownedwin.golden の owner.first) @test(sake::guests ownedwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 持たれるウィンドウを壊し始める途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn destroy_hidden(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, done: u32) -> Result<Reply, End> {
    if let Some(owned) = super::owned::owned_by(ctx.dll(), hwnd) {
        let count = ctx.dll().windows.values().filter(|window| super::family::owner_of(window.family) == Some(hwnd)).count();
        let window = ctx.dll().window(owned.0).ok_or(state("持たれるウィンドウが無い"))?;
        if count != 1 || window.visible || window.style & super::frame::WS_POPUP != 0 || window.life != Life::Alive {
            return Err(unsupported("DestroyWindow", User32Case::DestroyOwnerOfOthers));
        }
        return start_destroy(ctx, owned, Life::DestroyedByOwner, done);
    }
    send(ctx, hwnd, WM_DESTROY, Arg::Value(0), Arg::Value(0), Then::Destroy { hwnd, step: DestroyStep::Destroy, done })
}
