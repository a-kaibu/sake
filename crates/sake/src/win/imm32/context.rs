//! IME の入力文脈 (imm32 の `ImmGetContext`・`ImmReleaseContext`・`ImmAssociateContext`)。
//!
//! 全て Windows 実機 (guest/immctx.golden) で測った:
//! - ImmGetContext は自分のスレッドのウィンドウに付いた入力文脈を返す。始めはスレッドの既定の入力文脈 (NULL でない)
//!   で、外したウィンドウは NULL。最後のエラーは変えない。
//! - ImmAssociateContext(ウィンドウ, 入力文脈) は前の入力文脈を返す。付ける入力文脈が前と違うときだけ最後のエラーを 0
//!   にし、同じなら変えない。ImmAssociateContext(NULL, NULL) は NULL を返して最後のエラーを変えない。
//! - ImmReleaseContext は TRUE を返し、最後のエラーを変えない (同じ入力文脈を二度返しても TRUE)。
//!
//! 入力文脈の番号そのものは Windows で決まらない (user のハンドル)。測ったのは NULL でないことと、同じスレッドで
//! 同じ値になることなので、スレッドごとに [`FIRST_CONTEXT`] から順に番号を振る。

#[cfg(kani)]
mod proofs;

use kome::ThreadId;

use crate::end::End;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Imm32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::imm32::Imm32;
use crate::win::user32::Hwnd;
use crate::win::Reply;

/// 入力文脈の関数。
pub static APIS: [Api; 4] = [
    api!(Imm32, "ImmGetContext", imm_get_context),
    api!(Imm32, "ImmReleaseContext", imm_release_context),
    api!(Imm32, "ImmAssociateContext", imm_associate_context),
    api!(Imm32, "ImmGetDefaultIMEWnd", imm_get_default_ime_wnd),
];

/// 最初に作るスレッドの既定の入力文脈の番号。
pub const FIRST_CONTEXT: u32 = 0x0002_0001;

/// ImmAssociateContext が前の入力文脈 `current` から `requested` へ付け替えるときの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Association {
    /// 返す値 (前の入力文脈)。
    pub answer: u32,
    /// 付け替えが起きて最後のエラーを 0 にするか。
    pub changes: bool,
}

/// 前の入力文脈 `current` のウィンドウへ `requested` を付けるときの答え。
///
/// # 契約
/// - 後: 前の入力文脈を返し、`requested` が前と違うときだけ付け替えが起きる (guest/immctx.golden の detach・detach_again・attach) @test(sake::guests immctx::the_default_host_matches_windows) @kani(imm_association_changes)
///
/// 篩型で絞らない: 入力文脈の番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> Association)]
#[must_use]
pub const fn association(current: u32, requested: u32) -> Association {
    Association { answer: current, changes: current != requested }
}

/// `made` 個の既定の入力文脈を作った後で、次に作る番号。
///
/// # 契約
/// - 拒む: 番号が 32 ビットを超えれば `None`
/// - 後: [`FIRST_CONTEXT`] に `made` を足した番号 (NULL にならない) @test(sake::guests immctx::the_default_host_matches_windows) @kani(imm_association_changes)
///
/// 篩型で絞らない: 数はどの値でも (足すだけ)
#[flux_rs::spec(fn(u32) -> Option<u32>)]
#[must_use]
pub const fn next_default_context(made: u32) -> Option<u32> {
    FIRST_CONTEXT.checked_add(made)
}

/// ウィンドウ `hwnd` を作ったスレッドが呼び出したスレッドであることを確かめる。
///
/// # 契約
/// - 拒む: 無いウィンドウ、他のスレッドのウィンドウ (Windows で測っていない) なら `End`
/// - 後: 呼び出したスレッド @test(sake::guests immctx::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Imm32>, &str, Hwnd) -> Result<ThreadId, End>)]
fn own_window(ctx: &Ctx<'_, '_, Imm32>, api: &'static str, hwnd: Hwnd) -> Result<ThreadId, End> {
    let Some(owner) = super::needs::window_thread(ctx, hwnd) else { return Err(unsupported(api, Imm32Case::MissingWindow)) };
    if owner != ctx.thread() {
        return Err(unsupported(api, Imm32Case::OtherThreadsWindow));
    }
    Ok(owner)
}

/// スレッド `thread` の既定の入力文脈。まだ無ければ作る。
///
/// # 契約
/// - 拒む: 番号が尽きれば `End`
/// - 後: スレッドの既定の入力文脈 (同じスレッドはいつも同じ値) @test(sake::guests immctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番号が尽きたときは何も書かない
///
/// 篩型で絞らない: スレッドはどれでも (表を引くか足すだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, &str, ThreadId) -> Result<u32, End>)]
fn thread_default(ctx: &mut Ctx<'_, '_, Imm32>, api: &'static str, thread: ThreadId) -> Result<u32, End> {
    if let Some(&context) = ctx.dll().defaults.get(&thread) {
        return Ok(context);
    }
    let made = ctx.dll().made;
    let (Some(context), Some(next)) = (next_default_context(made), made.checked_add(1)) else { return Err(unsupported(api, Imm32Case::ContextsRunOut)) };
    let state = ctx.dll_mut();
    state.made = next;
    state.defaults.insert(thread, context);
    Ok(context)
}

/// 自分のスレッドのウィンドウ `hwnd` に今付いている入力文脈と、スレッドの既定の入力文脈。
///
/// # 契約
/// - 拒む: [`own_window`] と [`thread_default`] の拒むものなら `End`
/// - 後: 付け替えたウィンドウはその入力文脈 (外したなら 0)、他はスレッドの既定の入力文脈 @test(sake::guests immctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 既定の入力文脈を作った後では止まらない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, &str, Hwnd) -> Result<(u32, u32), End>)]
fn window_context(ctx: &mut Ctx<'_, '_, Imm32>, api: &'static str, hwnd: Hwnd) -> Result<(u32, u32), End> {
    let thread = own_window(ctx, api, hwnd)?;
    let default = thread_default(ctx, api, thread)?;
    let current = match ctx.dll().associations.get(&hwnd) {
        Some(&context) => context,
        None => default,
    };
    Ok((current, default))
}

/// `ImmGetContext(ウィンドウ)`。
///
/// # 契約
/// - 拒む: [`window_context`] の拒むものなら `End`
/// - 後: ウィンドウに今付いている入力文脈 (外したなら NULL)。最後のエラーは変えない (guest/immctx.golden の get・get_detached・get_attached) @test(sake::guests immctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 既定の入力文脈を作った後では止まらない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, (Hwnd,)) -> Result<Reply, End>)]
fn imm_get_context(ctx: &mut Ctx<'_, '_, Imm32>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    let (current, _) = window_context(ctx, "ImmGetContext", hwnd)?;
    Ok(Reply::Return(current))
}

/// `ImmReleaseContext(ウィンドウ, 入力文脈)`。
///
/// # 契約
/// - 拒む: [`window_context`] の拒むもの、スレッドの既定の他の入力文脈 (Windows で測っていない) なら `End`
/// - 後: TRUE。最後のエラーは変えない (guest/immctx.golden の release・release_again) @test(sake::guests immctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 既定の入力文脈を作った後で入力文脈を確かめて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, (Hwnd, u32)) -> Result<Reply, End>)]
fn imm_release_context(ctx: &mut Ctx<'_, '_, Imm32>, (hwnd, context): (Hwnd, u32)) -> Result<Reply, End> {
    const API: &str = "ImmReleaseContext";
    let (_, default) = window_context(ctx, API, hwnd)?;
    if context != default {
        return Err(unsupported(API, Imm32Case::UnknownContext));
    }
    Ok(Reply::Return(1))
}

/// `ImmAssociateContext(ウィンドウ, 入力文脈)`。
///
/// # 契約
/// - 拒む: NULL のウィンドウに NULL でない入力文脈 (Windows で測っていない)、[`window_context`] の拒むもの、NULL と既定の他の入力文脈なら `End`
/// - 後: NULL のウィンドウは NULL で最後のエラーを変えない。他は前の入力文脈を返し、[`association`] で付け替えが起きるときだけ付け替えて最後のエラーを 0 にする (guest/immctx.golden の detach・detach_again・attach・null_window) @test(sake::guests immctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 付け替えた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, (Hwnd, u32)) -> Result<Reply, End>)]
fn imm_associate_context(ctx: &mut Ctx<'_, '_, Imm32>, (hwnd, context): (Hwnd, u32)) -> Result<Reply, End> {
    const API: &str = "ImmAssociateContext";
    if hwnd.0 == 0 {
        if context != 0 {
            return Err(unsupported(API, Imm32Case::UnmeasuredNullWindow));
        }
        return Ok(Reply::Return(0));
    }
    let (current, default) = window_context(ctx, API, hwnd)?;
    if context != 0 && context != default {
        return Err(unsupported(API, Imm32Case::UnknownContext));
    }
    let change = association(current, context);
    if !change.changes {
        return Ok(Reply::Return(change.answer));
    }
    let associations = &mut ctx.dll_mut().associations;
    if context == default {
        associations.remove(&hwnd);
    } else {
        associations.insert(hwnd, context);
    }
    ctx.fail(WinError::SUCCESS, change.answer)
}

/// `ImmGetDefaultIMEWnd(ウィンドウ)`。
///
/// # 契約
/// - 拒む: NULL でない無いウィンドウと他のスレッドのウィンドウ、[`super::needs::default_ime_window`] の拒むものなら `End`
/// - 後: ウィンドウを一つも作っていなければ NULL。他はスレッドの既定の IME のウィンドウで、NULL のウィンドウでも、入力文脈を外したウィンドウでも同じ。最後のエラーは変えない @test(sake::guests immwnd::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルが尽きたときは何も書かない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, (Hwnd,)) -> Result<Reply, End>)]
fn imm_get_default_ime_wnd(ctx: &mut Ctx<'_, '_, Imm32>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    if hwnd.0 != 0 {
        own_window(ctx, "ImmGetDefaultIMEWnd", hwnd)?;
    }
    super::needs::default_ime_window(ctx).map(Reply::Return)
}
