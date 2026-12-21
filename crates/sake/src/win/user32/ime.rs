//! スレッドの IME の入り切り (user32 の WINNLSEnableIME)。
//!
//! Windows 実機 (guest/winnls.golden) の規則: スレッドの IME は初め入っている。WINNLSEnableIME は前の状態を返す。状態が
//! 変わらなければ何も送らず、最後のエラーも変えない。変わるなら、フォーカスのあるウィンドウ (引数で指すか NULL) へ
//! WM_IME_SETCONTEXT を 0・1 の順に送り、最後のエラーは 0 になる。フォーカスの無いスレッドの NULL は何も送らない (スレッドに
//! ウィンドウがあれば最後のエラーは 0、無ければ変えない)。

use std::collections::BTreeSet;

use kome::ThreadId;

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::seq::{self, Done, ISC_SHOWUIALL, Send, Step, WM_IME_SETCONTEXT};
use crate::win::user32::{Hwnd, User};

/// IME の入り切りの関数。
pub static APIS: [Api; 1] = [api!(User32, "WINNLSEnableIME", winnls_enable_ime)];

/// スレッドごとの IME の入り切り。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    /// WINNLSEnableIME で IME を切ったスレッド。
    off: BTreeSet<ThreadId>,
    /// ウィンドウがフォーカスを一度でも得たスレッド。
    entered: BTreeSet<ThreadId>,
}

impl Switches {
    /// スレッド `thread` のウィンドウがフォーカスを得たことを覚える。
    ///
    /// # 契約
    /// - 後: `thread` は一度でもフォーカスを得たスレッド @test(sake::guests winnls::the_default_host_matches_windows)
    /// - 変える: self.entered
    pub fn enter(&mut self, thread: ThreadId) {
        self.entered.insert(thread);
    }
}

/// 状態の変わる WINNLSEnableIME がすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Switch {
    /// ウィンドウへ WM_IME_SETCONTEXT を 0・1 の順に送り、最後のエラーを 0 にする。
    Announce(Hwnd),
    /// 何も送らず、最後のエラーを 0 にする。
    Silent,
    /// 何も送らず、最後のエラーも変えない。
    Untouched,
}

/// `hwnd` (0 は NULL) を渡して状態を変えるときにすること。`focus` はスレッドのフォーカスのあるウィンドウ、`entered` は一度でも
/// フォーカスを得たか、`windows` は、`hwnd` がスレッドのウィンドウか (NULL なら、スレッドにウィンドウがあるか)。
///
/// # 契約
/// - 拒む: スレッドのウィンドウでない `hwnd`、フォーカスのあるウィンドウと違う `hwnd`、一度もフォーカスを得ていないスレッドの `hwnd` なら、その場合 @kani(user_ime_switch)
/// - 後: 指したウィンドウか、NULL ならフォーカスのあるウィンドウへ送る。どちらも無ければ送らない @kani(user_ime_switch)
///
/// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, Option<Hwnd>, bool, bool) -> Result<Switch, User32Case>)]
pub(in crate::win::user32) const fn switch(hwnd: u32, focus: Option<Hwnd>, entered: bool, windows: bool) -> Result<Switch, User32Case> {
    match (hwnd, focus) {
        (0, Some(focus)) => Ok(Switch::Announce(focus)),
        (0, None) if windows => Ok(Switch::Silent),
        (0, None) => Ok(Switch::Untouched),
        (_, _) if !windows => Err(User32Case::ImeOtherThreadWindow),
        (_, Some(focus)) if focus.0 != hwnd => Err(User32Case::ImeUnfocusedWindow),
        (_, None) if !entered => Err(User32Case::ImeBeforeFocus),
        (_, _) => Ok(Switch::Announce(Hwnd(hwnd))),
    }
}

/// `WINNLSEnableIME(ウィンドウ, 入れるか)`。
///
/// # 契約
/// - 拒む: 状態が変わるときに [`switch`] の拒む形なら `End`
/// - 後: 前の状態 (初めは TRUE) を返す。このモジュールの頭の規則 @test(sake::guests winnls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を変えた後で列を始める途中で止まる
/// - 順序: 状態を変えてからメッセージを送る
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn winnls_enable_ime(ctx: &mut Ctx<'_, '_, User>, (hwnd, enable): (u32, u32)) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let user = ctx.dll();
    let was = !user.ime.off.contains(&thread);
    let on = enable != 0;
    if was == on {
        return Ok(Reply::Return(u32::from(was)));
    }
    let focus = user.queues.get(&thread).and_then(|queue| queue.focus);
    let windows = user.windows.iter().any(|(handle, window)| window.thread == thread && (hwnd == 0 || handle.0 == hwnd));
    let form = switch(hwnd, focus, user.ime.entered.contains(&thread), windows).map_err(|case| unsupported("WINNLSEnableIME", case))?;
    let off = &mut ctx.dll_mut().ime.off;
    if on {
        off.remove(&thread);
    } else {
        off.insert(thread);
    }
    let steps = match form {
        Switch::Announce(target) => {
            let context = |active| Step::Send(Send::values(target, WM_IME_SETCONTEXT, active, ISC_SHOWUIALL));
            vec![Step::Succeed, context(0), context(1), Step::Succeed]
        }
        Switch::Silent => vec![Step::Succeed],
        Switch::Untouched => return Ok(Reply::Return(u32::from(was))),
    };
    seq::run(ctx, thread, steps, Done::Value(u32::from(was)))
}
