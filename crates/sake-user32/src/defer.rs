//! BeginDeferWindowPos・DeferWindowPos・EndDeferWindowPos: 子のウィンドウの置き場所をまとめて変える。
//!
//! Windows 実機 (guest/defer.golden): EndDeferWindowPos は、覚えた順にウィンドウごとの WM_WINDOWPOSCHANGING と WM_NCCALCSIZE を
//! 送り (この間はどのウィンドウも動かない)、全てのウィンドウを置いてから、覚えた順に WM_WINDOWPOSCHANGED を送る。同じウィンドウを
//! 二度覚えれば二度置く。

use sake_save::Save;
use sake_user32_core::batch;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use sake::win::args::{Coord, Extent, Flags, Number};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::state;

use crate::cases::User32Case;
use crate::child::arrange::arranged;
use crate::family::Family;
use crate::input::{self, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use crate::moving::{slide, standing, unchanged};
use crate::place::WM_NCCALCSIZE;
use crate::seq::{self, Check, Done, Effect, Param, Send, Step};
use crate::{Hwnd, Rect, User};

/// まとめて窓を動かす関数。
pub(crate) static APIS: [Api; 3] = [
    row!(User32, "BeginDeferWindowPos", portable begin_defer_window_pos),
    row!(User32, "DeferWindowPos", portable defer_window_pos),
    row!(User32, "EndDeferWindowPos", portable end_defer_window_pos),
];

/// 束に覚えた一つのウィンドウ: SetWindowPos の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Deferred {
    /// ウィンドウ。
    #[save(1)]
    pub(crate) hwnd: Hwnd,
    /// 後ろの窓。
    #[save(2)]
    pub(crate) after: u32,
    /// 渡した位置と大きさ (x、y、cx、cy)。
    #[save(3)]
    pub(crate) given: [u32; 4],
    /// 旗。
    #[save(4)]
    pub(crate) flags: u32,
}

/// まだ終えていない束。
pub type Batches = batch::Batches<Deferred>;

/// BeginDeferWindowPos。`count` は覚える数の見込みで、超えて覚えてもハンドルは変わらない。
///
/// # 契約
/// - 拒む: 負の数は ERROR_INVALID_PARAMETER で NULL。ハンドルの番号が尽きたら `End`
/// - 後: 新しい束のハンドル @test(sake::guests defer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Number,)) -> Result<Reply, End>)]
fn begin_defer_window_pos(ctx: &mut Ctx<'_, '_, User>, (count,): (Number,)) -> Result<Reply, End> {
    if count.0.cast_signed() < 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let handle = ctx.dll_mut().batches.begin().ok_or(unsupported("BeginDeferWindowPos", User32Case::DeferHandlesExhausted))?;
    Ok(Reply::Return(handle))
}

/// DeferWindowPos。
///
/// # 契約
/// - 拒む: 無い束は ERROR_INVALID_DWP_HANDLE、無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で NULL (束は残る)
/// - 後: ウィンドウの置き場所を覚えて、同じ束のハンドル @test(sake::guests defer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Number, Hwnd, Hwnd, Coord, Coord, Extent, Extent, Flags)) -> Result<Reply, End>)]
fn defer_window_pos(ctx: &mut Ctx<'_, '_, User>, (batch, hwnd, after, x, y, cx, cy, flags): (Number, Hwnd, Hwnd, Coord, Coord, Extent, Extent, Flags)) -> Result<Reply, End> {
    if !ctx.dll().batches.is_open(batch.0) {
        return ctx.fail(WinError::INVALID_DWP_HANDLE, 0);
    }
    if ctx.dll().window(hwnd.0).is_none() {
        return ctx.fail(WinError::INVALID_WINDOW_HANDLE, 0);
    }
    let given = [x.0, y.0, cx.0, cy.0].map(i32::cast_unsigned);
    let kept = ctx.dll_mut().batches.add(batch.0, Deferred { hwnd, after: after.0, given, flags: flags.0 });
    if !kept {
        return Err(state("覚える束が無い"));
    }
    Ok(Reply::Return(batch.0))
}

/// EndDeferWindowPos。
///
/// # 契約
/// - 拒む: 無い束は ERROR_INVALID_DWP_HANDLE で FALSE
/// - 後: 束を消す。親の違うウィンドウがあれば何も送らずに TRUE で、最後のエラーは ERROR_HWNDS_HAVE_DIFF_PARENT。他は覚えた順に置いて TRUE @test(sake::guests defer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 束を消した後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Number,)) -> Result<Reply, End>)]
fn end_defer_window_pos(ctx: &mut Ctx<'_, '_, User>, (batch,): (Number,)) -> Result<Reply, End> {
    let Some(entries) = ctx.dll_mut().batches.end(batch.0) else {
        return ctx.fail(WinError::INVALID_DWP_HANDLE, FALSE);
    };
    let user = ctx.dll();
    let parents = entries.iter().filter_map(|entry| user.window(entry.hwnd.0).map(|_| user.parent_of(entry.hwnd)));
    if !batch::one_parent(parents) {
        ctx.set_last_error(WinError::HWNDS_HAVE_DIFF_PARENT)?;
        return Ok(Reply::Return(TRUE));
    }
    let steps = entries.into_iter().map(Step::Deferred).collect();
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// 覚えた一つのウィンドウを置く段。
///
/// # 契約
/// - 拒む: 子でないウィンドウと別のスレッドのウィンドウは `End`。[`arranged`] の拒むもの
/// - 後: 壊されたウィンドウは何も送らない。他は SetWindowPos の子の段で、WM_WINDOWPOSCHANGED は [`Step::Hold`] で束の終わりに回す @test(sake::guests defer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルと語はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Deferred) -> Result<Vec<Step>, End>)]
pub(crate) fn arrange(ctx: &mut Ctx<'_, '_, User>, entry: Deferred) -> Result<Vec<Step>, End> {
    const API: &str = "EndDeferWindowPos";
    let thread = ctx.thread();
    let Some(window) = ctx.dll().window(entry.hwnd.0) else { return Ok(Vec::new()) };
    let Family::Child { parent, .. } = window.family else { return Err(unsupported(API, User32Case::DeferredTopWindow)) };
    if window.thread != thread {
        return Err(unsupported(API, User32Case::DeferredOtherThread));
    }
    ctx.dll().refuse_minimized(API, entry.hwnd)?;
    let [x, y, cx, cy] = entry.given;
    if crate::family::shown(ctx.dll(), parent) {
        return Err(unsupported(API, User32Case::DeferredInShownParent));
    }
    let steps = arranged(ctx, entry.hwnd, parent, [entry.after, x, y, cx, cy, entry.flags])?;
    held(ctx.dll_mut(), steps)
}

/// 束の一つのウィンドウの、後で行う変更。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Change {
    /// WM_NCCALCSIZE の答えを待っている (大きさの変わるウィンドウ)。
    #[save(1)]
    Calculating,
    /// 長方形とクライアントの長方形を置く (画面の座標)。
    #[save(2)]
    Place {
        /// ウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// 長方形。
        #[save(2)]
        rect: Rect,
        /// クライアントの長方形。
        #[save(3)]
        client: Rect,
    },
    /// 大きさを変えずに `rect` へ運ぶ。
    #[save(3)]
    Slide {
        /// ウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// 移す先 (画面の座標)。
        #[save(2)]
        rect: Rect,
    },
    /// 並びを替える、見せる、隠す。
    #[save(4)]
    Effect(#[save(1)] Effect),
}

/// 後で行う変更と、その WM_WINDOWPOSCHANGED の段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Commit {
    /// 変更。
    #[save(1)]
    pub(crate) change: Change,
    /// WM_WINDOWPOSCHANGED の段。
    #[save(2)]
    pub(crate) send: Send,
}

/// SetWindowPos の子の段を束の中の形にする: 尋ねる段は束の確かめにし、変更と WM_WINDOWPOSCHANGED は、全てのウィンドウに
/// 尋ね終えるまで回す。
///
/// # 契約
/// - 拒む: 束の中の形を測っていない段 (WM_CHILDACTIVATE、描き直し) があれば `End`
/// - 後: WM_WINDOWPOSCHANGING の確かめは [`Check::Batched`]、WM_NCCALCSIZE の確かめは [`Check::BatchCalc`]、変更と WM_WINDOWPOSCHANGED の組は [`Step::Postpone`] @test(sake::guests defer::the_default_host_matches_windows)
/// - 変える: user (運ぶ形の移す先を忘れる)
/// - 失敗: 変えうる user — 移す先を忘れた後で拒む
///
/// 篩型で絞らない: 段はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&mut User, Vec<Step>) -> Result<Vec<Step>, End>)]
pub(crate) fn held(user: &mut User, steps: Vec<Step>) -> Result<Vec<Step>, End> {
    let refused = || unsupported("EndDeferWindowPos", User32Case::DeferredShape);
    let mut change = Change::Calculating;
    let mut out = Vec::new();
    for step in steps {
        if let Step::Send(send) = step {
            match send.message {
                WM_WINDOWPOSCHANGED => out.push(Step::Postpone(Commit { change, send })),
                WM_WINDOWPOSCHANGING => {
                    let check = if let Check::Requested(hwnd) = send.check { Check::Batched(hwnd) } else { send.check };
                    out.push(Step::Send(Send { check, ..send }));
                }
                WM_NCCALCSIZE => {
                    let Check::CalcSize(hwnd) = send.check else { return Err(refused()) };
                    out.push(Step::Send(Send { check: Check::BatchCalc(hwnd), ..send }));
                }
                _ => return Err(refused()),
            }
        } else if let Step::Effect(Effect::Unplace(_)) = step {
            out.push(step);
        } else if let Step::Effect(Effect::Slide(hwnd)) = step {
            let rect = user.placing.remove(&hwnd).ok_or(state("移す先の長方形が無い"))?;
            change = Change::Slide { hwnd, rect };
        } else if let Step::Effect(effect) = step {
            change = Change::Effect(effect);
        } else {
            return Err(refused());
        }
    }
    Ok(out)
}

/// 回した変更を行い、その置き場所の WINDOWPOS を持つ WM_WINDOWPOSCHANGED の段を返す。
///
/// 同じウィンドウを二度覚えたとき、一度目の WM_WINDOWPOSCHANGED の WINDOWPOS は一度目の置き場所 (guest/defer.golden)。
///
/// # 契約
/// - 拒む: 大きさの答えの無い変更と、無いウィンドウは内部の不変条件の違反
/// - 後: 変更の済んだ置き場所の WINDOWPOS を持つ段 @test(sake::guests defer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 変更の後で止まる
///
/// 篩型で絞らない: 段はどの形でも (変更を行って写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Commit) -> Result<Step, End>)]
pub(crate) fn commit(ctx: &mut Ctx<'_, '_, User>, Commit { change, send }: Commit) -> Result<Step, End> {
    match change {
        Change::Calculating => return Err(state("大きさの答えの無い束の変更")),
        Change::Place { hwnd, rect, client } => {
            let (user, surfaces, _) = crate::needs::surfaces(ctx);
            user.place(surfaces, hwnd, rect, client).ok_or(state("移すウィンドウが無い"))?;
        }
        Change::Slide { hwnd, rect } => {
            ctx.dll_mut().placing.insert(hwnd, rect);
            let (user, surfaces, _) = crate::needs::surfaces(ctx);
            slide(user, surfaces, hwnd)?;
        }
        Change::Effect(effect) => {
            let (user, surfaces, env) = crate::needs::surfaces(ctx);
            input::apply(user, surfaces, env, effect)?;
        }
    }
    let user = ctx.dll();
    let lparam = if let Param::Placed { hwnd, after, flags } = send.lparam {
        Param::Pos(standing(user, hwnd, after, flags)?)
    } else if let Param::Reshaped { hwnd, after, flags, since } = send.lparam {
        Param::Pos(standing(user, hwnd, after, flags | unchanged(user, hwnd, since)?)?)
    } else {
        send.lparam
    };
    Ok(Step::Send(Send { lparam, ..send }))
}
