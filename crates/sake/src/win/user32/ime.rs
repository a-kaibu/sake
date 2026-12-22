//! スレッドの IME: 入り切り (user32 の WINNLSEnableIME) と、既定の IME のウィンドウ (imm32 の ImmGetDefaultIMEWnd の答え)。
//!
//! 1252 の Windows (CI、guest/winnls.golden) の WINNLSEnableIME は、いつも FALSE と ERROR_CALL_NOT_IMPLEMENTED で何も送らない。
//!
//! 日本語版 Windows (808、guest/winnls.ja-golden・imewnd.ja-golden) の規則: スレッドの IME は初め入っている。WINNLSEnableIME は前の状態を
//! 返す。状態が変わらなければ何も送らず、最後のエラーも変えない。変わるなら、引数のウィンドウ (フォーカスが無くても。NULL ならフォーカスの
//! あるウィンドウ) へ WM_IME_SETCONTEXT を 0・1 の順に送り、最後のエラーは 0 になる。無いウィンドウと、フォーカスの無いスレッドの NULL は、
//! 状態だけを変えて最後のエラーを 0 にする。ウィンドウの無いスレッドの NULL は、最後のエラーも変えない。切ったままでも、フォーカスの
//! 移りは入っているときと同じ WM_IME_SETCONTEXT を送る。フォーカスを得たことの無いプロセスで初めて送ったときだけ、最後のエラーは
//! ERROR_INVALID_HANDLE で終わる。
//!
//! 既定の IME のウィンドウは、ウィンドウのあるスレッドに一つある。WM_IME_CONTROL の IMC_CLOSESTATUSWINDOW と IMC_OPENSTATUSWINDOW には 0 を返し、
//! 最後のエラーは 0 になる。閉じている間は、フォーカスの移りで WM_IME_NOTIFY (IMN_OPENSTATUSWINDOW と IMN_CLOSESTATUSWINDOW) を送らない。

#[cfg(kani)]
mod proofs;

use std::collections::{BTreeMap, BTreeSet};

use kome::ThreadId;

use crate::end::End;
use crate::win::Reply;
use crate::run::CodePage;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::seq::{self, Done, ISC_SHOWUIALL, Step, WM_IME_SETCONTEXT};
use crate::win::user32::{Hwnd, User};

/// WM_IME_CONTROL。
const WM_IME_CONTROL: u32 = 0x0283;
/// IMC_CLOSESTATUSWINDOW。
const IMC_CLOSESTATUSWINDOW: u32 = 0x21;
/// IMC_OPENSTATUSWINDOW。
const IMC_OPENSTATUSWINDOW: u32 = 0x22;
/// 止めたときの名前。
const OWN: &str = "既定の IME のウィンドウ";

/// IME の入り切りの関数。
pub static APIS: [Api; 1] = [
    api!(User32, "WINNLSEnableIME", winnls_enable_ime),
];

/// スレッドごとの IME の状態。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    /// WINNLSEnableIME で IME を切ったスレッド。
    off: BTreeSet<ThreadId>,
    /// ウィンドウがフォーカスか WINNLSEnableIME で WM_IME_SETCONTEXT を受けたことのあるスレッド。
    started: BTreeSet<ThreadId>,
    /// 既定の IME のウィンドウ (初めて尋ねたときに番号を決め、スレッドのウィンドウが無くなれば消える)。
    windows: BTreeMap<ThreadId, Hwnd>,
    /// IMC_CLOSESTATUSWINDOW で状態の窓を閉じたスレッド。
    closed: BTreeSet<ThreadId>,
}

impl Switches {
    /// スレッド `thread` のウィンドウがフォーカスを得た。
    ///
    /// # 契約
    /// - 後: WM_IME_SETCONTEXT を受けたことのあるスレッドにする @test(sake::guests winnls_matches_japanese_windows)
    /// - 変える: self.started
    ///
    /// 篩型で絞らない: スレッドはどれでも (足すだけ)
    #[flux_rs::spec(fn(&mut Self, ThreadId))]
    pub(in crate::win::user32) fn focused(&mut self, thread: ThreadId) {
        self.started.insert(thread);
    }

    /// `hwnd` が既定の IME のウィンドウなら、そのスレッド。
    ///
    /// # 契約
    /// - 拒む: 既定の IME のウィンドウでなければ `None`
    /// - 後: そのウィンドウを持つスレッド @test(sake::guests imewnd::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self, u32) -> Option<ThreadId>)]
    pub(in crate::win::user32) fn owner(&self, hwnd: u32) -> Option<ThreadId> {
        self.windows.iter().find(|(_, window)| window.0 == hwnd).map(|(thread, _)| *thread)
    }

    /// スレッド `thread` の状態の窓が閉じているか。
    ///
    /// # 契約
    /// - 後: IMC_CLOSESTATUSWINDOW の後で開けていなければ真 @test(sake::guests imewnd::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: スレッドはどれでも (表を引くだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self, ThreadId) -> bool)]
    pub(in crate::win::user32) fn status_closed(&self, thread: ThreadId) -> bool {
        self.closed.contains(&thread)
    }

    /// スレッド `thread` の最後のウィンドウが無くなった。
    ///
    /// # 契約
    /// - 後: 既定の IME のウィンドウと、その状態の窓の開け閉めを忘れる @test(sake::guests imewnd::the_default_host_matches_windows)
    /// - 変える: self.windows, self.closed
    ///
    /// 篩型で絞らない: スレッドはどれでも (表から除くだけ)
    #[flux_rs::spec(fn(&mut Self, ThreadId))]
    pub(in crate::win::user32) fn windowless(&mut self, thread: ThreadId) {
        self.windows.remove(&thread);
        self.closed.remove(&thread);
    }

    /// スレッド `thread` が終わった。
    ///
    /// # 契約
    /// - 後: そのスレッドの IME の状態を全て忘れる @test(sake::guests winnls::the_default_host_matches_windows)
    /// - 変える: self.windows, self.closed, self.off, self.started
    ///
    /// 篩型で絞らない: スレッドはどれでも (表から除くだけ)
    #[flux_rs::spec(fn(&mut Self, ThreadId))]
    pub(in crate::win::user32) fn exited(&mut self, thread: ThreadId) {
        self.windowless(thread);
        self.off.remove(&thread);
        self.started.remove(&thread);
    }
}

/// WINNLSEnableIME の引数のウィンドウ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Named {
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
pub(in crate::win::user32) enum Switch {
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
#[flux_rs::spec(fn(Named, Option<Hwnd>, bool) -> Result<Switch, User32Case>)]
pub(in crate::win::user32) const fn switch(named: Named, focus: Option<Hwnd>, windows: bool) -> Result<Switch, User32Case> {
    match (named, focus) {
        (Named::Own(window), _) | (Named::Null, Some(window)) => Ok(Switch::Announce(window)),
        (Named::Null, None) if !windows => Ok(Switch::Untouched),
        (Named::Missing, _) if !windows => Err(User32Case::ImeWindowlessThread),
        (Named::Null | Named::Missing, _) => Ok(Switch::Silent),
        (Named::Foreign, _) => Err(User32Case::ImeOtherThreadsWindow),
    }
}

/// `hwnd` が既定の IME のウィンドウでないことを確かめる (ウィンドウの表に無いので、無いウィンドウの答えを返す前に見る)。
///
/// # 契約
/// - 拒む: 既定の IME のウィンドウなら `End`
/// - 後: 他なら `Ok(())` @test(sake::guests imewnd::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, u32) -> Result<(), End>)]
pub(in crate::win::user32) fn not_ime(user: &User, hwnd: u32) -> Result<(), End> {
    match user.ime.owner(hwnd) {
        Some(_) => Err(unsupported(OWN, User32Case::ImeWindow)),
        None => Ok(()),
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
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn winnls_enable_ime(ctx: &mut Ctx<'_, '_, User>, (hwnd, enable): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "WINNLSEnableIME";
    match ctx.core().code_page {
        CodePage::Western => return ctx.fail(WinError::CALL_NOT_IMPLEMENTED, FALSE),
        CodePage::Japanese => {}
    }
    let thread = ctx.at().thread;
    let user = ctx.dll();
    let was = !user.ime.off.contains(&thread);
    let on = enable != 0;
    if was == on {
        return Ok(Reply::Return(u32::from(was)));
    }
    not_ime(user, hwnd)?;
    let named = match (hwnd, user.window(hwnd).map(|window| window.thread == thread)) {
        (0, _) => Named::Null,
        (_, None) => Named::Missing,
        (_, Some(true)) => Named::Own(Hwnd(hwnd)),
        (_, Some(false)) => Named::Foreign,
    };
    let focus = user.queues.get(&thread).and_then(|queue| queue.focus);
    let windows = user.windows.values().any(|window| window.thread == thread);
    let form = switch(named, focus, windows).map_err(|case| unsupported(API, case))?;
    let last = match form {
        Switch::Announce(_) if user.ime.started.is_empty() => Step::Error(WinError::INVALID_HANDLE),
        Switch::Announce(_) if !user.ime.started.contains(&thread) => return Err(unsupported(API, User32Case::ImeFirstOnThread)),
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
            ime.started.insert(thread);
            let context = |active| Step::tell(target, WM_IME_SETCONTEXT, active, ISC_SHOWUIALL);
            seq::run(ctx, thread, vec![Step::Succeed, context(0), context(1), last], Done::Value(u32::from(was)))
        }
        Switch::Silent => ctx.fail(WinError::SUCCESS, u32::from(was)),
        Switch::Untouched => Ok(Reply::Return(u32::from(was))),
    }
}

/// 呼んだスレッドの既定の IME のウィンドウ (ImmGetDefaultIMEWnd)。初めてなら番号を決める。
///
/// # 契約
/// - 拒む: ウィンドウの番号が尽きれば `End`
/// - 後: スレッドにウィンドウがあれば、いつも同じ番号。無ければ `None` @test(sake::guests imewnd::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番号が尽きたときは何も書かない
pub(in crate::win) fn default_window(ctx: &mut Ctx<'_, '_, User>) -> Result<Option<Hwnd>, End> {
    let thread = ctx.at().thread;
    let user = ctx.dll_mut();
    if let Some(window) = user.ime.windows.get(&thread) {
        return Ok(Some(*window));
    }
    if !user.windows.values().any(|window| window.thread == thread) {
        return Ok(None);
    }
    let window = user.take_hwnd().ok_or(End::Limit(kome::Resource::HostMemory))?;
    user.ime.windows.insert(thread, window);
    Ok(Some(window))
}

/// スレッド `owner` の既定の IME のウィンドウへのメッセージ (SendMessageA)。
///
/// # 契約
/// - 拒む: 他のスレッドの既定の IME のウィンドウと、WM_IME_CONTROL の状態の窓の開け閉め (lParam は 0) でないメッセージなら `End`
/// - 後: 状態の窓の開け閉めを覚え、最後のエラーを 0 にして 0 @test(sake::guests imewnd::the_default_host_matches_windows) @test(sake::guests imewnd_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 覚えた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番号と引数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, u32, u32, u32) -> Result<Reply, End>)]
pub(in crate::win::user32) fn control(ctx: &mut Ctx<'_, '_, User>, owner: ThreadId, message: u32, wparam: u32, lparam: u32) -> Result<Reply, End> {
    if owner != ctx.at().thread || message != WM_IME_CONTROL || lparam != 0 {
        return Err(unsupported(OWN, User32Case::ImeWindow));
    }
    let closed = &mut ctx.dll_mut().ime.closed;
    match wparam {
        IMC_CLOSESTATUSWINDOW => {
            closed.insert(owner);
        }
        IMC_OPENSTATUSWINDOW => {
            closed.remove(&owner);
        }
        _ => return Err(unsupported(OWN, User32Case::ImeWindow)),
    }
    ctx.fail(WinError::SUCCESS, 0)
}

/// 入力文脈の変化を、フォーカスのあるウィンドウ `target` へ WM_IME_NOTIFY で知らせ、TRUE と最後のエラー 0 で終える (imm32)。
///
/// # 契約
/// - 拒む: 列を始められなければ `End`
/// - 後: `notices` の順に WM_IME_NOTIFY (lParam は 0) を送ってから TRUE。最後のエラーは送る前と終わりに 0 @test(sake::guests imewnd_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (送るだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [Option<u32>; 3]) -> Result<Reply, End>)]
pub(in crate::win) fn notify(ctx: &mut Ctx<'_, '_, User>, target: Hwnd, notices: [Option<u32>; 3]) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let mut steps = vec![Step::Succeed];
    for code in notices.into_iter().flatten() {
        steps.push(Step::tell(target, super::defproc::WM_IME_NOTIFY, code, 0));
    }
    steps.push(Step::Succeed);
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}
