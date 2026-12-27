//! スレッドの IME の入り切り (user32 の WINNLSEnableIME) と、入力文脈の変化の知らせ (既定の IME のウィンドウは [`super::imewnd`])。
//!
//! 1252 の Windows (CI、guest/winnls.golden) の WINNLSEnableIME は、いつも FALSE と ERROR_CALL_NOT_IMPLEMENTED で何も送らない。
//!
//! 日本語版 Windows (808、guest/winnls.ja-golden・imewnd.ja-golden) の規則: スレッドの IME は初め入っている。WINNLSEnableIME は前の状態を
//! 返す。状態が変わらなければ何も送らず、最後のエラーも変えない。変わるなら、引数のウィンドウ (フォーカスが無くても。NULL ならフォーカスの
//! あるウィンドウ) へ WM_IME_SETCONTEXT を 0・1 の順に送り、最後のエラーは 0 になる。無いウィンドウと、フォーカスの無いスレッドの NULL は、
//! 状態だけを変えて最後のエラーを 0 にする。ウィンドウの無いスレッドの NULL は、最後のエラーも変えない。切ったままでも、フォーカスの
//! 移りは入っているときと同じ WM_IME_SETCONTEXT を送る。フォーカスを得たことの無いプロセスで初めて送ったときだけ、最後のエラーは
//! ERROR_INVALID_HANDLE で終わる。

#[cfg(kani)]
mod proofs;

use crate::seq::Words;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake::win::args::Bool32;
use sake_ordered::BTreeSet;

use kome::ThreadId;

use sake::end::End;
use sake::win::Reply;
use sake::run::CodePage;
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::seq::{self, Done, ISC_SHOWUIALL, Step, WM_IME_NOTIFY, WM_IME_SETCONTEXT};
use crate::{Hwnd, User};

/// IME の入り切りの関数。
pub static APIS: [Api; 1] = [
    row!(User32, "WINNLSEnableIME", winnls_enable_ime),
];

/// スレッドごとの IME の状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Switches {
    /// WINNLSEnableIME で IME を切ったスレッド。
    #[save(1)]
    off: BTreeSet<ThreadId>,
}

impl Switches {
    /// スレッド `thread` が終わった。
    ///
    /// # 契約
    /// - 後: そのスレッドの入り切りを忘れる @test(sake::guests winnls::the_default_host_matches_windows)
    /// - 変える: self.off
    ///
    /// 篩型で絞らない: スレッドはどれでも (表から除くだけ)
    #[flux_rs::spec(fn(&mut Self, ThreadId))]
    pub(crate) fn exited(&mut self, thread: ThreadId) {
        self.off.remove(&thread);
    }
}

/// WINNLSEnableIME の引数のウィンドウ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Named {
    /// NULL。
    Null,
    /// 無いウィンドウ。
    Missing,
    /// 呼んだスレッドのウィンドウ。
    Own(Hwnd),
    /// 他のスレッドのウィンドウ。
    Foreign,
}

/// 状態の変わる WINNLSEnableIME がすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Switch {
    /// ウィンドウへ WM_IME_SETCONTEXT を 0・1 の順に送る。
    Announce(Hwnd),
    /// 何も送らず、最後のエラーを 0 にする。
    Silent,
    /// 何も送らず、最後のエラーも変えない。
    Untouched,
}

/// 引数のウィンドウ `named` で状態を変えるときにすること。`focus` はスレッドのフォーカスのあるウィンドウ、`windows` はスレッドに
/// ウィンドウがあるか。
///
/// # 契約
/// - 拒む: 他のスレッドのウィンドウと、ウィンドウの無いスレッドの無いウィンドウなら、その場合 @kani(user_ime_switch)
/// - 後: 指したウィンドウか、NULL ならフォーカスのあるウィンドウへ送る。無いウィンドウと、フォーカスの無いスレッドの NULL は送らない @kani(user_ime_switch) @test(sake::guests imewnd_matches_japanese_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
pub(crate) const fn switch(named: Named, focus: Option<Hwnd>, windows: bool) -> Result<Switch, User32Case> {
    match (named, focus) {
        (Named::Own(window), _) | (Named::Null, Some(window)) => Ok(Switch::Announce(window)),
        (Named::Null, None) if !windows => Ok(Switch::Untouched),
        (Named::Missing, _) if !windows => Err(User32Case::ImeWindowlessThread),
        (Named::Null | Named::Missing, _) => Ok(Switch::Silent),
        (Named::Foreign, _) => Err(User32Case::ImeOtherThreadsWindow),
    }
}

/// `WINNLSEnableIME(ウィンドウ, 入れるか)`。
///
/// # 契約
/// - 拒む: 状態が変わるときに [`switch`] の拒む形、既定の IME のウィンドウ、このスレッドで初めて送るのに他のスレッドが受けたことのあるときなら `End`
/// - 後: 1252 なら FALSE と ERROR_CALL_NOT_IMPLEMENTED。932 なら前の状態 (初めは TRUE)。このモジュールの頭の規則 @test(sake::guests winnls::the_default_host_matches_windows) @test(sake::guests winnls_matches_japanese_windows) @test(sake::guests imewnd_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を変えた後で列を始める途中で止まる
/// - 順序: 状態を変えてからメッセージを送る
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Bool32)) -> Result<Reply, End>)]
fn winnls_enable_ime(ctx: &mut Ctx<'_, '_, User>, (hwnd, enable): (Hwnd, Bool32)) -> Result<Reply, End> {
    const API: &str = "WINNLSEnableIME";
    match ctx.core().code_page {
        CodePage::Western => return ctx.fail(WinError::CALL_NOT_IMPLEMENTED, FALSE),
        CodePage::Japanese => {}
    }
    let thread = ctx.at().thread;
    let user = ctx.dll();
    let was = !user.ime.off.contains(&thread);
    let on = enable.0 != 0;
    if was == on {
        return Ok(Reply::Return(u32::from(was)));
    }
    super::imewnd::absent(user, hwnd.0)?;
    let named = match (hwnd.0, user.window(hwnd.0).map(|window| window.thread == thread)) {
        (0, _) => Named::Null,
        (_, None) => Named::Missing,
        (_, Some(true)) => Named::Own(hwnd),
        (_, Some(false)) => Named::Foreign,
    };
    let (focus, started) = user.queues.get(&thread).map(|queue| (queue.focus.hwnd(), queue.ime_started)).absent(Absent::NotFound, (None, false));
    let windows = user.windows.values().any(|window| window.thread == thread);
    let form = switch(named, focus, windows).map_err(|case| unsupported(API, case))?;
    let last = match form {
        Switch::Announce(_) if !user.queues.ime_started() => Step::Error(WinError::INVALID_HANDLE),
        Switch::Announce(_) if !started => return Err(unsupported(API, User32Case::ImeFirstOnThread)),
        Switch::Announce(_) | Switch::Silent | Switch::Untouched => Step::Succeed,
    };
    let ime = &mut ctx.dll_mut().ime;
    if on {
        ime.off.remove(&thread);
    } else {
        ime.off.insert(thread);
    }
    match form {
        Switch::Announce(target) => {
            super::msg::ensure_queue_in(ctx, thread)?;
            super::msg::queue(ctx.dll_mut(), thread)?.ime_started = true;
            let context = |active| Step::tell(target, Words { message: WM_IME_SETCONTEXT, wparam: active, lparam: ISC_SHOWUIALL });
            seq::run(ctx, thread, vec![Step::Succeed, context(0), context(1), last], Done::Value(u32::from(was)))
        }
        Switch::Silent => ctx.fail(WinError::SUCCESS, u32::from(was)),
        Switch::Untouched => Ok(Reply::Return(u32::from(was))),
    }
}

/// 入力文脈の変化を、フォーカスのあるウィンドウ `target` へ WM_IME_NOTIFY で知らせ、TRUE と最後のエラー 0 で終える (imm32)。
///
/// # 契約
/// - 拒む: 列を始められなければ `End`
/// - 後: `notices` の順に WM_IME_NOTIFY (lParam は 0) を送ってから TRUE。最後のエラーは送る度の前と終わりに 0 @test(sake::guests imewnd_matches_japanese_windows) @test(sake::guests imestatus_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (送るだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [Option<u32>; 3]) -> Result<Reply, End>)]
pub fn notify(ctx: &mut Ctx<'_, '_, User>, target: Hwnd, notices: [Option<u32>; 3]) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let mut steps = Vec::new();
    for code in notices.into_iter().flatten() {
        steps.push(Step::Succeed);
        steps.push(Step::tell(target, Words { message: WM_IME_NOTIFY, wparam: code, lparam: 0 }));
    }
    steps.push(Step::Succeed);
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

impl User {
    /// ウィンドウ `hwnd` の入力文脈を ImmAssociateContext(ウィンドウ, NULL) で外したか (WM_IME_SETCONTEXT の既定の処理は、外したウィンドウには
    /// WM_IME_NOTIFY を送らない。Windows 実機 guest/showpopcap.golden)。
    ///
    /// # 契約
    /// - 後: 外して付け直していなければ真 @test(sake::guests showpopcap::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[must_use]
    pub(super) fn ime_detached(&self, hwnd: Hwnd) -> bool {
        self.ime_contexts.get(&hwnd) == Some(&0)
    }
}
