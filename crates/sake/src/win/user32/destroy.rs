//! ウィンドウの破棄の順序 (DestroyWindow の WM_UAHDESTROYWINDOW・隠す・WM_DESTROY を親から子へ・WM_NCDESTROY を子から親へ)。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use super::api::{WM_DESTROY, WM_NCDESTROY, WM_UAHDESTROYWINDOW, send, window_or_fail};
use kome::ThreadId;
use super::{Hwnd, Rect};
use crate::win::error::WinError;
use crate::end::End;
use crate::win::api::{FALSE, unsupported};
use crate::win::callback::{Arg, DestroyStep, Then};
use crate::win::{Reply, state};
use super::clipboard::{Announced, WM_RENDERALLFORMATS};

/// ウィンドウの寿命の段階。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Life {
    /// CreateWindowExA の途中。
    Creating,
    /// 作り終えた。
    Alive,
    /// DestroyWindow の途中。
    Destroying,
    /// 持ち主の DestroyWindow が続けて壊している途中 (壊し終えたら持ち主の破棄に戻る)。
    DestroyingWithOwner,
}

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
        Life::Creating | Life::Destroying | Life::DestroyingWithOwner => return Err(unsupported(API, User32Case::DestroyDyingWindow)),
    }
    // 見えないダイアログの中の、知らせない子のコントロール (Windows 実機 guest/richedit.golden の destroy.edit)。
    if let Some(control) = super::control::own_control(ctx.dll(), Hwnd(hwnd))
        && super::control::remove::removable(ctx.dll(), control)
        && !ctx.dll().clipboard.holds(Hwnd(hwnd))
    {
        super::control::remove::remove(ctx, control)?;
        return Ok(Reply::Return(done));
    }
    let window = ctx.dll().window(hwnd).ok_or(state("壊すウィンドウが無い"))?;
    if matches!((window.family, &window.role), (super::Family::Child { .. }, super::Role::Control(_)))
        && (super::control::remove::notifying(ctx.dll(), Hwnd(hwnd)).is_none() || super::control::hide::quiet_child(ctx.dll(), Hwnd(hwnd)).is_none())
    {
        return Err(unsupported(API, User32Case::DestroyBusyChild));
    }
    if let Some(window) = ctx.dll_mut().windows.get_mut(&Hwnd(hwnd)) {
        window.life = Life::Destroying;
    }
    start_destroy(ctx, Hwnd(hwnd), done)
}

/// # 契約
/// - 拒む: 破棄の途中のウィンドウが無ければ内部の不変条件の違反。隠す段の拒むもの
/// - 後: WM_UAHDESTROYWINDOW の後、子は親へ知らせて隠し ([`super::child::leave`])、他は見えるか活性なら隠す列を始め、どちらでもなければ [`destroy_hidden`] へ進む。WM_DESTROY の後は WM_NCDESTROY を送り、その後でウィンドウを忘れ、持ち主の破棄の途中なら持ち主の破棄に戻り、他は `done` を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 隠す列を始める途中で止まる
/// - 順序: 隠す → 持ち主にしたウィンドウの破棄 → WM_DESTROY → WM_NCDESTROY → 忘れる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Hwnd, DestroyStep, u32) -> Result<Reply, End>)]
pub(super) fn destroy_step(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, step: DestroyStep, done: u32) -> Result<Reply, End> {
    match step {
        DestroyStep::UahDestroy => {
            if let Some(super::Family::Child { parent, id }) = ctx.dll().window(hwnd.0).map(|window| window.family) {
                return super::child::leave(ctx, thread, hwnd, (parent, id), done);
            }
            let steps = hide_steps(ctx, hwnd)?;
            if steps.is_empty() {
                return destroy_hidden(ctx, hwnd, done);
            }
            super::seq::run(ctx, thread, steps, super::seq::Done::Destroy { hwnd, done })
        }
        DestroyStep::Render => disown(ctx, hwnd, Announced::Disowned { hwnd, step: DestroyStep::Disowned, done }),
        DestroyStep::Disowned => send(ctx, hwnd, WM_DESTROY, Arg::Value(0), Arg::Value(0), Then::Destroy { hwnd, step: DestroyStep::Destroy, done }),
        DestroyStep::ChildRender(index) => {
            let child = descendant(ctx, hwnd, index).ok_or(state("壊す子孫が無い"))?;
            disown(ctx, child, Announced::Disowned { hwnd, step: DestroyStep::ChildDisowned(index), done })
        }
        DestroyStep::ChildDisowned(index) => {
            let child = descendant(ctx, hwnd, index).ok_or(state("壊す子孫が無い"))?;
            send(ctx, child, WM_DESTROY, Arg::Value(0), Arg::Value(0), Then::Destroy { hwnd, step: DestroyStep::ChildDestroy(index), done })
        }
        DestroyStep::Destroy => destroy_child(ctx, hwnd, 0, done),
        DestroyStep::ChildDestroy(index) => destroy_child(ctx, hwnd, index.saturating_add(1), done),
        DestroyStep::ChildNcDestroy => {
            let leaf = super::family::first_leaf(ctx.dll(), hwnd).ok_or(state("壊した子孫が無い"))?;
            ctx.dll_mut().clipboard.forget(leaf);
            let window = ctx.dll_mut().forget(leaf).ok_or(state("壊した子孫が無い"))?;
            super::needs::release_props(ctx, &window.props);
            nc_destroy_next(ctx, hwnd, done)
        }
        DestroyStep::NcDestroy => {
            ctx.dll_mut().clipboard.forget(hwnd);
            let window = ctx.dll_mut().forget(hwnd).ok_or(state("破棄の途中のウィンドウが無い"))?;
            super::needs::release_props(ctx, &window.props);
            match (window.life, super::family::owner(window.family)) {
                // 持ち主の破棄の途中なら、持ち主を隠した後から続ける。
                (Life::DestroyingWithOwner, Some(owner)) => destroy_hidden(ctx, owner, done),
                (Life::Creating | Life::Alive | Life::Destroying | Life::DestroyingWithOwner, _) => Ok(Reply::Return(done)),
            }
        }
    }
}

/// 壊す持ち主の、持ち主にしたウィンドウ `owned` を壊し始める (Windows 実機 guest/ownedpop.golden の destroy.owner・
/// guest/ownedtool.golden・ownedwin.golden の owner.first: 持ち主を隠した後、WM_DESTROY の前に、持ち主にしたウィンドウを DestroyWindow と
/// 同じ順に壊し終える)。壊し終えたら持ち主の破棄に戻る。
///
/// # 契約
/// - 拒む: 持ち主にしたウィンドウが他にもある (`more`。壊す順を測っていない) か、`owned` が作成か破棄の途中なら `End`
/// - 後: `owned` を持ち主と壊している途中にし、最後のエラーを 0 にして WM_UAHDESTROYWINDOW を送る @test(sake::guests ownedpop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `owned` を破棄の途中にした後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 値はどの値でも (続きへ渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, bool, u32) -> Result<Reply, End>)]
fn destroy_owned(ctx: &mut Ctx<'_, '_, User>, owned: Hwnd, more: bool, done: u32) -> Result<Reply, End> {
    const API: &str = "DestroyWindow";
    if more {
        return Err(unsupported(API, User32Case::DestroyManyOwned));
    }
    let window = ctx.dll_mut().windows.get_mut(&owned).ok_or(state("持ち主にしたウィンドウが無い"))?;
    match window.life {
        Life::Alive => window.life = Life::DestroyingWithOwner,
        Life::Creating | Life::Destroying | Life::DestroyingWithOwner => return Err(unsupported(API, User32Case::DestroyDyingWindow)),
    }
    start_destroy(ctx, owned, done)
}

/// ウィンドウ `hwnd` の破棄が最後のエラーを 0 にするか (子の破棄は変えない。Windows 実機 guest/childwin.golden の destroy.first)。
///
/// # 契約
/// - 後: 子のウィンドウなら偽、他は真 @test(sake::guests childwin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn clears_error(user: &User, hwnd: Hwnd) -> bool {
    user.window(hwnd.0).is_none_or(|window| super::family::listed(window.family))
}

/// 破棄の途中にしたウィンドウ `hwnd` の、最初のメッセージを送る。
///
/// # 契約
/// - 拒む: 送り先のウィンドウが無ければ内部の不変条件の違反
/// - 後: 子でなければ最後のエラーを 0 にして、WM_UAHDESTROYWINDOW を送る (Windows 実機 guest/createerr.golden・menuicon.golden・showframed.golden: 壊し始めると、WM_UAHDESTROYWINDOW の前に 0 になる) @test(sake::guests createerr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 値はどの値でも (続きへ渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn start_destroy(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, done: u32) -> Result<Reply, End> {
    if clears_error(ctx.dll(), hwnd) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    send(ctx, hwnd, WM_UAHDESTROYWINDOW, Arg::Value(0), Arg::Value(0), Then::Destroy { hwnd, step: DestroyStep::UahDestroy, done })
}

/// 子孫の WM_DESTROY を親が先の順に送る (`index` 番目から)。送り終えたら子孫の WM_NCDESTROY へ移る (Windows: 親の WM_DESTROY の後で
/// 子孫の WM_DESTROY、子孫の WM_NCDESTROY を子が先の順に送ってから親の WM_NCDESTROY)。
///
/// # 契約
/// - 拒む: 送り先のウィンドウが無ければ内部の不変条件の違反
/// - 後: `index` 番目の子孫があれば破棄の途中にして WM_DESTROY を送り、無ければ [`nc_destroy_next`]。次に壊す子孫か、子孫を壊し終えた子の `hwnd` にフォーカスがあれば、先に親へ移す (Windows 実機 guest/childnest.golden の destroy.child.focused) @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests childnest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 子を破棄の途中にした後で送り先が無いと分かる (内部の不変条件の違反)
///
/// 篩型で絞らない: 位置と値はどの値でも (範囲外の位置は子孫の終わり)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
pub(super) fn destroy_child(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, index: u32, done: u32) -> Result<Reply, End> {
    let next = descendant(ctx, hwnd, index);
    let losing = next.unwrap_or(hwnd);
    if let Some(super::Family::Child { parent, .. }) = ctx.dll().window(losing.0).map(|window| window.family)
        && super::child::focused(ctx.dll(), losing)
    {
        let thread = ctx.thread();
        return super::seq::run(ctx, thread, vec![super::seq::Step::Focus(parent)], super::seq::Done::Descendants { hwnd, index, done });
    }
    let Some(child) = next else { return nc_destroy_next(ctx, hwnd, done) };
    if let Some(window) = ctx.dll_mut().windows.get_mut(&child) {
        window.life = Life::Destroying;
    }
    if ctx.dll().clipboard.owner() == Some(child) {
        return send(ctx, child, WM_RENDERALLFORMATS, Arg::Value(0), Arg::Value(0), Then::Destroy { hwnd, step: DestroyStep::ChildRender(index), done });
    }
    send(ctx, child, WM_DESTROY, Arg::Value(0), Arg::Value(0), Then::Destroy { hwnd, step: DestroyStep::ChildDestroy(index), done })
}

/// 親が先の順の `index` 番目の子孫。
fn descendant(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, index: u32) -> Option<Hwnd> {
    let doomed = super::family::descendants(ctx.dll(), hwnd);
    usize::try_from(index).ok().and_then(|at| doomed.get(at)).copied()
}

/// WM_RENDERALLFORMATS が戻った後、壊す窓 `owner` がまだクリップボードの持ち主なら持ち主でなくし、`after` へ続ける。
///
/// # 契約
/// - 拒む: [`super::clipboard::announce`] の拒むもの
/// - 後: 描かなかった形式を外し、外したか開いて変えていれば知らせて (開いていれば無い文字の形式を足す)、`after` へ続ける @test(sake::guests clipboard2::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 知らせる途中で止まる
fn disown(ctx: &mut Ctx<'_, '_, User>, owner: Hwnd, after: Announced) -> Result<Reply, End> {
    let notice = if ctx.dll().clipboard.owner() == Some(owner) { ctx.dll_mut().clipboard.disown() } else { None };
    match (notice, after) {
        (Some(notice), after) => super::clipboard::announce(ctx, notice, after),
        (None, Announced::Disowned { hwnd, step, done }) => {
            let thread = ctx.thread();
            destroy_step(ctx, thread, hwnd, step, done)
        }
        (None, Announced::Value(value)) => Ok(Reply::Return(value)),
    }
}

/// 子を持たない最初の子孫へ WM_NCDESTROY を送る。子孫が無ければ (親へ知らせる子でなければ最後のエラーを 0 にして) `hwnd` へ送る (Windows 実機
/// guest/ovlstatic.golden: WM_DESTROY の手続きが最後のエラーを 1234 にしても、壊すウィンドウの WM_NCDESTROY には 0 で入る)。
///
/// # 契約
/// - 拒む: 送り先のウィンドウが無ければ内部の不変条件の違反
/// - 後: 子孫があればその WM_NCDESTROY、無ければ (子でなければ) 最後のエラーを 0 にして `hwnd` の WM_NCDESTROY を送る答え @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests ovlstatic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 値はどの値でも (続きへ渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
fn nc_destroy_next(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, done: u32) -> Result<Reply, End> {
    let (target, step, clears) = nc_destroy_target(hwnd, super::family::first_leaf(ctx.dll(), hwnd));
    if clears && clears_error(ctx.dll(), hwnd) {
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
pub(super) const fn nc_destroy_target(hwnd: Hwnd, leaf: Option<Hwnd>) -> (Hwnd, DestroyStep, bool) {
    match leaf {
        Some(leaf) => (leaf, DestroyStep::ChildNcDestroy, false),
        None => (hwnd, DestroyStep::NcDestroy, true),
    }
}

/// 見えるウィンドウ `hwnd` (長方形 `rect`、持ち主があるか `owned`) を隠す段: SWP_HIDEWINDOW の WM_WINDOWPOSCHANGING・隠す・WM_WINDOWPOSCHANGED
/// (Windows 実機の DestroyWindow と SetWindowPos の SWP_HIDEWINDOW、guest/showagain.golden・guest/swphide.golden)。
///
/// # 契約
/// - 後: WM_WINDOWPOSCHANGING (位置 0、旗 0x97)・隠す・WM_WINDOWPOSCHANGED (今の位置と大きさ、旗 0x20001897。持ち主つきのウィンドウ `owned` には 0x20000000 が立たない、guest/ownedform.golden の destroy.form) の 3 段 @test(sake::guests ownedform::the_default_host_matches_windows) @test(sake::guests swphide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長方形はどの値でも (写すだけ)
pub(super) fn hiding_steps(hwnd: Hwnd, rect: Rect, owned: bool) -> [super::seq::Step; 3] {
    use super::seq::{Check, Effect, Param, Send, Step, WindowPos};
    let size = [rect.left, rect.top, rect.right.wrapping_sub(rect.left), rect.bottom.wrapping_sub(rect.top)];
    let pos = |rect, flags| Param::Pos(WindowPos { hwnd, after: 0, rect, flags });
    let send = |message, lparam| Step::Send(Send { hwnd, message, wparam: Param::Value(0), lparam, check: Check::Nothing });
    [
        send(super::input::WM_WINDOWPOSCHANGING, pos([0; 4], SWP_HIDE)),
        Step::Effect(Effect::Hide(hwnd)),
        send(super::input::WM_WINDOWPOSCHANGED, pos(size, if owned { SWP_HIDDEN_OWNED } else { SWP_HIDDEN })),
    ]
}

/// SetWindowPos・DestroyWindow が隠すときの旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW)。
pub(super) const SWP_HIDE: u32 = 0x0097;
/// 隠した後の WM_WINDOWPOSCHANGED の旗 (Windows 実機。EndDialog も同じ、guest/dxmenu.golden)。
pub(super) const SWP_HIDDEN: u32 = 0x2000_1897;
/// 持ち主つきのウィンドウを隠した後の WM_WINDOWPOSCHANGED の旗 (Windows 実機 guest/ownedform.golden の destroy.form)。
const SWP_HIDDEN_OWNED: u32 = 0x0000_1897;

/// ウィンドウを壊す前に隠す段 (Windows 実機: 見えれば隠してから、活性なら非活性にする。隠れた活性のウィンドウは
/// 非活性にするだけ、guest/swphide.golden の destroy)。何もしなければ空。
///
/// # 契約
/// - 拒む: [`deactivate`] の拒むもの。ウィンドウが無ければ内部の不変条件の違反
/// - 後: 見えれば WM_WINDOWPOSCHANGING・隠す・WM_WINDOWPOSCHANGED の段。活性なら (隠れていても) 活性を外して、前面なら非活性化の段を、前面でなければフォーカスだけを外す段を足す。大きさ 0 の見える持ち主があれば、持ち主にも WM_ACTIVATEAPP を送る。見えれば最後に並べ直しの段 @test(sake::guests qlieform::the_default_host_matches_windows) @test(sake::guests swphide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
fn hide_steps(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Vec<super::seq::Step>, End> {
    use super::seq::{Effect, Step};
    let window = ctx.dll().window(hwnd.0).ok_or(state("壊すウィンドウが無い"))?;
    let visible = window.visible;
    let owned = super::family::owner(window.family).is_some();
    let mut steps = if visible { hiding_steps(hwnd, window.window, owned).to_vec() } else { Vec::new() };
    if ctx.dll().desktop.activation.active() == Some(hwnd) {
        steps.extend(deactivate(ctx, hwnd)?);
    }
    if visible {
        steps.push(Step::Effect(Effect::Arranged));
    }
    Ok(steps)
}

/// 壊す活性のウィンドウ `hwnd` の活性を外し、非活性にする段。
///
/// # 契約
/// - 拒む: 同じプロセスに大きさ 0 の持ち主の他に見えるウィンドウがあれば `End` (前面でなく、直の持ち主が隠れていて、見えるのが持ち主を辿った先だけのときは扱う)。ウィンドウが無ければ内部の不変条件の違反
/// - 後: 活性を外して、前面なら非活性化の段、前面でなければフォーカスだけを外す段 @test(sake::guests childnest::the_default_host_matches_windows) @test(sake::guests showframed::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<Vec<super::seq::Step>, End>)]
fn deactivate(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Vec<super::seq::Step>, End> {
    const API: &str = "DestroyWindow";
    let owner = super::family::owner(ctx.dll().window(hwnd.0).ok_or(state("壊すウィンドウが無い"))?.family);
    // 他のプロセスの見えるウィンドウは活性を受け継がず、無いときと同じ非活性化をする (Windows 実機 guest/fgchain.c)。
    let process = ctx.core().process;
    let mut visible_tops = Vec::new();
    for (other, entry) in &ctx.dll().windows {
        // 大きさ 0 の持ち主だけが見えて残るとき (Delphi の TApplication。guest/qlieform.golden)、活性は持ち主へ移らない。
        let empty_owner = Some(*other) == owner && entry.window.size() == (0, 0);
        if *other != hwnd && !empty_owner && super::family::listed(entry.family) && entry.visible {
            visible_tops.push((*other, entry.thread));
        }
    }
    let behind = ctx.dll().desktop.activation.behind();
    // 隠れた持ち主の上の、前面でない組の持ち主は、見えていても活性を受け継がない (Windows 実機 guest/wizshow.golden の destroy.form)。
    let heirless = behind && owner.is_some_and(|owner| ctx.dll().window(owner.0).is_some_and(|window| !window.visible));
    let mut others = false;
    for (other, thread) in visible_tops {
        others |= ctx.env().kernel.process_of(thread).map_err(End::from)? == process && !(heirless && super::group::above(ctx.dll(), hwnd, other));
    }
    if others {
        return Err(unsupported(API, User32Case::DestroyActiveWithOthers));
    }
    ctx.dll_mut().desktop.activation.deactivate();
    // 前面でない活性のウィンドウは、非活性化のメッセージを送らずにフォーカスだけを外す (Windows 実機 guest/showframed.golden)。
    if behind {
        return Ok(vec![super::seq::Step::DropFocus]);
    }
    Ok(match owner {
        Some(owner) => super::form::deactivation_steps(hwnd, owner),
        None => super::input::deactivation_steps(hwnd, super::input::OTHER_APP_THREAD),
    })
}

/// 隠したウィンドウの破棄を続ける: 持ち主にしたウィンドウがあれば先に壊し (壊し終えるとここへ戻る)、無ければ WM_DESTROY を送る。
///
/// # 契約
/// - 拒む: [`destroy_owned`] の拒むもの。ウィンドウが無ければ内部の不変条件の違反
/// - 後: 持ち主にしたウィンドウがあれば [`destroy_owned`]、無ければ、クリップボードの持ち主なら先に WM_RENDERALLFORMATS を送り、WM_DESTROY を送り、戻れば WM_NCDESTROY へ続ける答え (Windows 実機 guest/ownedwin.golden の owner.first) @test(sake::guests ownedwin::the_default_host_matches_windows) @test(sake::guests clipboard2::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 持ち主にしたウィンドウを壊し始める途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn destroy_hidden(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, done: u32) -> Result<Reply, End> {
    if let Some((owned, more)) = super::family::owned(ctx.dll(), hwnd) {
        return destroy_owned(ctx, owned, more, done);
    }
    if ctx.dll().clipboard.owner() == Some(hwnd) {
        return send(ctx, hwnd, WM_RENDERALLFORMATS, Arg::Value(0), Arg::Value(0), Then::Destroy { hwnd, step: DestroyStep::Render, done });
    }
    send(ctx, hwnd, WM_DESTROY, Arg::Value(0), Arg::Value(0), Then::Destroy { hwnd, step: DestroyStep::Destroy, done })
}
