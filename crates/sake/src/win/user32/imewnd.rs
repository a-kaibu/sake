//! スレッドの既定の IME のウィンドウ (imm32 の `ImmGetDefaultIMEWnd` が返す、クラス `IME` のウィンドウ)。
//!
//! 全て Windows 実機 (guest/immwnd.golden) で測った:
//! - ウィンドウを作ったスレッドは既定の IME のウィンドウを一つ持つ。クラスは `IME`、様式は 0x8C000000 (WS_POPUP・WS_DISABLED・
//!   WS_CLIPSIBLINGS)、作ったスレッドは持ち主のスレッド。
//! - このウィンドウへの WM_IME_CONTROL の IMC_CLOSESTATUSWINDOW と IMC_OPENSTATUSWINDOW は 0 を返して最後のエラーを 0 にし、
//!   ゲストのウィンドウには何も送らない。
//!
//! ゲストの作ったウィンドウの表 ([`User::windows`]) には入れない: Z 順・列挙・活性化・「スレッドの最初のウィンドウ」のどれにも
//! 数えない。表に無いハンドルの答え (ERROR_INVALID_WINDOW_HANDLE) は [`absent`] だけが作り、このウィンドウを無いウィンドウと
//! 取り違える前に止める (規則 owners)。

#[cfg(kani)]
mod proofs;

use std::collections::BTreeMap;

use kome::ThreadId;

use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

use super::{Hwnd, Life, User};

/// クラスの名前。
pub(super) const CLASS: &[u8] = b"IME";
/// 様式 (WS_POPUP・WS_DISABLED・WS_CLIPSIBLINGS)。
const STYLE: u32 = 0x8C00_0000;
/// WM_IME_CONTROL。
const WM_IME_CONTROL: u32 = 0x0283;
/// WM_IME_CONTROL の IMC_CLOSESTATUSWINDOW。
const IMC_CLOSESTATUSWINDOW: u32 = 0x0021;
/// WM_IME_CONTROL の IMC_OPENSTATUSWINDOW。
const IMC_OPENSTATUSWINDOW: u32 = 0x0022;
/// 測っていない使い方の終わりに書く API。
const API: &str = "ImmGetDefaultIMEWnd";

/// スレッドごとの既定の IME のウィンドウ (初めて尋ねたときにハンドルを取る)。
#[derive(Debug, Default)]
pub struct ImeWindows {
    of: BTreeMap<ThreadId, Hwnd>,
}

impl ImeWindows {
    /// ハンドル `hwnd` が既定の IME のウィンドウなら、その持ち主のスレッド。
    ///
    /// # 契約
    /// - 拒む: 既定の IME のウィンドウでなければ `None`
    /// - 後: 持ち主のスレッド @test(sake::guests immwnd::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Option<ThreadId>)]
    pub(super) fn owner(&self, hwnd: u32) -> Option<ThreadId> {
        self.of.iter().find(|(_, own)| own.0 == hwnd).map(|(&thread, _)| thread)
    }

    /// 終わったスレッドのものを忘れる。
    ///
    /// # 契約
    /// - 後: `thread` は既定の IME のウィンドウを持たない @test(the_gui_scenario_matches_windows)
    /// - 変える: self.of
    pub(super) fn forget(&mut self, thread: ThreadId) {
        self.of.remove(&thread);
    }
}

/// 既定の IME のウィンドウを尋ねるスレッドの立場。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Standing {
    /// プロセスがまだウィンドウを一つも作っていない (NULL)。
    Before,
    /// 生きているウィンドウを持つ (既定の IME のウィンドウがある)。
    Alive,
    /// 他: 全て壊した後、他のスレッドだけがウィンドウを持つ、作成か破棄の途中だけ (Windows で測っていない)。
    Unmeasured,
}

/// プロセスがウィンドウのハンドルを渡したことがあるか (`given`) と、スレッドが生きているウィンドウを持つか (`alive`) から立場。
///
/// # 契約
/// - 後: 生きているウィンドウを持てば `Alive`、一つも渡していなければ `Before`、他は `Unmeasured` @kani(user_ime_window)
#[flux_rs::spec(fn(bool, bool) -> Standing)]
pub(super) const fn standing(given: bool, alive: bool) -> Standing {
    match (given, alive) {
        (_, true) => Standing::Alive,
        (false, false) => Standing::Before,
        (true, false) => Standing::Unmeasured,
    }
}

/// 既定の IME のウィンドウへ送ったメッセージの答え。
///
/// # 契約
/// - 拒む: WM_IME_CONTROL の IMC_CLOSESTATUSWINDOW と IMC_OPENSTATUSWINDOW の他は `None` (Windows で測っていない)
/// - 後: 0 @kani(user_ime_window) @test(sake::guests immwnd::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号と引数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32, u32) -> Option<u32>)]
pub(super) const fn control_answer(message: u32, command: u32, lparam: u32) -> Option<u32> {
    match (message, command, lparam) {
        (WM_IME_CONTROL, IMC_CLOSESTATUSWINDOW | IMC_OPENSTATUSWINDOW, 0) => Some(0),
        _ => None,
    }
}

/// スレッド `thread` の立場。
///
/// # 契約
/// - 後: [`standing`] の立場 @test(sake::guests immwnd::the_default_host_matches_windows)
fn standing_of(user: &User, thread: ThreadId) -> Standing {
    let alive = user.windows.values().any(|window| window.thread == thread && window.life == Life::Alive);
    standing(user.next_hwnd != 0, alive)
}

/// スレッド `thread` の既定の IME のウィンドウ。まだ無ければハンドルを取る。
///
/// # 契約
/// - 拒む: 立場が `Unmeasured` なら `Unsupported`、ハンドルが尽きれば `Limit`
/// - 後: ウィンドウを一つも作っていなければ 0、生きているウィンドウを持つスレッドは (いつも同じ) ハンドル @test(sake::guests immwnd::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 変えうる user — ハンドルが尽きたときは何も書かない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くか取るだけ)
#[flux_rs::spec(fn(&mut User, ThreadId) -> Result<u32, End>)]
pub(in crate::win) fn default_window(user: &mut User, thread: ThreadId) -> Result<u32, End> {
    match standing_of(user, thread) {
        Standing::Before => return Ok(0),
        Standing::Unmeasured => return Err(unsupported(API, User32Case::ImeWindowWithoutWindows)),
        Standing::Alive => {}
    }
    if let Some(own) = user.ime_windows.of.get(&thread) {
        return Ok(own.0);
    }
    let own = user.take_hwnd().ok_or(End::Limit(kome::Resource::HostMemory))?;
    user.ime_windows.of.insert(thread, own);
    Ok(own.0)
}

/// `hwnd` が、測った使い方のできる既定の IME のウィンドウか。
///
/// # 契約
/// - 拒む: 他のスレッドのもの、持ち主のスレッドのウィンドウを全て壊した後のものなら `Unsupported`
/// - 後: 呼んだスレッドの既定の IME のウィンドウなら真、既定の IME のウィンドウでなければ偽 @test(sake::guests immwnd::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, u32) -> Result<bool, End>)]
pub(super) fn is_own(ctx: &Ctx<'_, '_, User>, hwnd: u32) -> Result<bool, End> {
    let Some(owner) = ctx.dll().ime_windows.owner(hwnd) else { return Ok(false) };
    if owner != ctx.thread() || standing_of(ctx.dll(), owner) != Standing::Alive {
        return Err(unsupported(API, User32Case::ImeWindowOtherUse));
    }
    Ok(true)
}

/// GetWindowLongW の答え。
///
/// # 契約
/// - 拒む: GWL_STYLE の他なら `Unsupported` (Windows で測っていない)
/// - 後: 様式 @test(sake::guests immwnd::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Result<Reply, End>)]
pub(super) fn long(index: u32) -> Result<Reply, End> {
    if index == super::longs::GWL_STYLE { Ok(Reply::Return(STYLE)) } else { Err(unsupported(API, User32Case::ImeWindowOtherUse)) }
}

/// SendMessageW が既定の IME のウィンドウへ送ったときの答え。
///
/// # 契約
/// - 拒む: [`control_answer`] の拒むメッセージなら `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: 最後のエラーを 0 にして [`control_answer`] の答え @test(sake::guests immwnd::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番号と引数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn sent(ctx: &mut Ctx<'_, '_, User>, (message, wparam, lparam): (u32, u32, u32)) -> Result<Reply, End> {
    let answer = control_answer(message, wparam, lparam).ok_or(unsupported(API, User32Case::ImeWindowOtherUse))?;
    ctx.fail(WinError::SUCCESS, answer)
}

/// ゲストの作ったウィンドウの表に無いハンドル `hwnd` の最後のエラー。ERROR_INVALID_WINDOW_HANDLE を作るのはここだけ。
///
/// # 契約
/// - 拒む: 既定の IME のウィンドウと、引き継いだコンボボックスの開く一覧の番号 ([`super::derived::refuse_list`]) なら `Unsupported` (その API で使うのを測っていない)
/// - 後: ERROR_INVALID_WINDOW_HANDLE @test(sake::guests immwnd::the_default_host_matches_windows) @test(sake::guests gdipgfx::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, u32) -> Result<WinError, End>)]
pub(in crate::win) fn absent(user: &User, hwnd: u32) -> Result<WinError, End> {
    super::derived::refuse_list(user, Hwnd(hwnd))?;
    if user.ime_windows.owner(hwnd).is_some() { Err(unsupported(API, User32Case::ImeWindowOtherUse)) } else { Ok(WinError::INVALID_WINDOW_HANDLE) }
}

/// ゲストの作ったウィンドウの表に無いハンドル `hwnd` の答え。
///
/// # 契約
/// - 拒む: [`absent`] の拒むハンドルか、最後のエラーを書けなければ `End`
/// - 後: 最後のエラーを ERROR_INVALID_WINDOW_HANDLE にして `value` を返す答え @test(sake::guests immwnd::the_default_host_matches_windows) @test(sake::guests msgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ハンドルと答えはどの値でも (表を引いて返すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32) -> Result<Reply, End>)]
pub(super) fn missing(ctx: &mut Ctx<'_, '_, User>, hwnd: u32, value: u32) -> Result<Reply, End> {
    let error = absent(ctx.dll(), hwnd)?;
    ctx.fail(error, value)
}
