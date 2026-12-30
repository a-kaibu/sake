//! スレッドの既定の IME のウィンドウ (imm32 の `ImmGetDefaultIMEWnd` が返す、クラス `IME` のウィンドウ)。
//!
//! 全て Windows 実機 (guest/immwnd.golden と guest/imewnd.golden) で測った:
//! - ウィンドウを作ったスレッドは既定の IME のウィンドウを一つ持つ。クラスは `IME`、様式は 0x8C000000 (WS_POPUP・WS_DISABLED・
//!   WS_CLIPSIBLINGS)、作ったスレッドは持ち主のスレッド。
//! - このウィンドウへの WM_IME_CONTROL の IMC_CLOSESTATUSWINDOW と IMC_OPENSTATUSWINDOW は 0 を返して最後のエラーを 0 にし、
//!   ゲストのウィンドウには何も送らない。閉じている間は、フォーカスの移りで WM_IME_NOTIFY (IMN_OPENSTATUSWINDOW と
//!   IMN_CLOSESTATUSWINDOW) を送らない (guest/imewnd.golden・imewnd.ja-golden)。
//! - スレッドの最後のウィンドウを壊すと、既定の IME のウィンドウも状態の窓の開け閉めも無くなる (guest/imewnd.golden の none.again)。
//!
//! ゲストの作ったウィンドウの表 ([`User::windows`]) には入れない: Z 順・列挙・活性化・「スレッドの最初のウィンドウ」のどれにも
//! 数えない。表に無いハンドルの答え (ERROR_INVALID_WINDOW_HANDLE) は [`absent`] だけが作り、このウィンドウを無いウィンドウと
//! 取り違える前に止める。

#[cfg(kani)]
mod proofs;

use sake_save::Save;
use sake::win::args::{Lparam, MessageNumber, Wparam};
use sake_ordered::BTreeMap;

use kome::ThreadId;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

use super::{Hwnd, User};
use crate::inherited::Inherited;
use sake_user32_core::stray::Handles;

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

/// 一つのスレッドの IME のウィンドウ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Pair {
    /// 既定の IME のウィンドウ。
    default: Hwnd,
    /// 日本語の Windows で並んで居る、文字の入力のためのウィンドウ (初めて列挙したときにハンドルを取る)。
    text: Option<Hwnd>,
    /// IMC_CLOSESTATUSWINDOW で状態の窓を閉じたか。
    closed: bool,
}

/// スレッドごとの IME のウィンドウ (初めて尋ねたときにハンドルを取り、スレッドのウィンドウが無くなれば消える)。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct ImeWindows {
    of: BTreeMap<ThreadId, Pair>,
}

impl sake_user32_core::send::Windows for ImeWindows {
    fn thread_of(&self, hwnd: Hwnd) -> Option<ThreadId> {
        self.owner(hwnd.0)
    }
}

impl ImeWindows {
    /// ハンドル `hwnd` が既定の IME のウィンドウか文字の入力のためのウィンドウなら、その持ち主のスレッド。
    ///
    /// # 契約
    /// - 拒む: どちらでもなければ `None`
    /// - 後: 持ち主のスレッド @test(sake::guests immwnd::the_default_host_matches_windows)
    pub(super) fn owner(&self, hwnd: u32) -> Option<ThreadId> {
        self.of.iter().find(|(_, own)| own.default.0 == hwnd || own.text == Some(Hwnd(hwnd))).map(|(&thread, _)| thread)
    }

    /// スレッド `thread` の状態の窓が閉じているか。
    ///
    /// # 契約
    /// - 後: IMC_CLOSESTATUSWINDOW の後で開けていなければ真 @test(sake::guests imewnd::the_default_host_matches_windows)
    #[must_use]
    pub(super) fn status_closed(&self, thread: ThreadId) -> bool {
        self.of.get(&thread).is_some_and(|own| own.closed)
    }

    /// スレッド `thread` の最後のウィンドウが無くなった。
    ///
    /// # 契約
    /// - 後: 既定の IME のウィンドウと、その状態の窓の開け閉めを忘れる @test(sake::guests imewnd::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, ThreadId))]
    pub(super) fn windowless(&mut self, thread: ThreadId) {
        self.of.remove(&thread);
    }
}

/// WM_IME_CONTROL の、状態の窓への操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StatusWindow {
    /// IMC_CLOSESTATUSWINDOW。
    Close,
    /// IMC_OPENSTATUSWINDOW。
    Open,
}

/// 既定の IME のウィンドウへ送ったメッセージのする操作。
///
/// # 契約
/// - 拒む: lParam が 0 の WM_IME_CONTROL の IMC_CLOSESTATUSWINDOW と IMC_OPENSTATUSWINDOW の他は `None` (Windows で測っていない) @kani(user_ime_window)
/// - 後: 番号の指す操作 @kani(user_ime_window) @test(sake::guests immwnd::the_default_host_matches_windows)
pub(super) const fn control(message: u32, command: u32, lparam: u32) -> Option<StatusWindow> {
    match (message, command, lparam) {
        (WM_IME_CONTROL, IMC_CLOSESTATUSWINDOW, 0) => Some(StatusWindow::Close),
        (WM_IME_CONTROL, IMC_OPENSTATUSWINDOW, 0) => Some(StatusWindow::Open),
        _ => None,
    }
}

/// スレッド `thread` の既定の IME のウィンドウ。まだ無ければハンドルを取る。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば、その資源
/// - 後: スレッドにウィンドウがあれば、いつも同じハンドル。無ければ `None` @test(sake::guests immwnd::the_default_host_matches_windows) @test(sake::guests imewnd::the_default_host_matches_windows)
/// - 失敗: 変えうる user — ハンドルが尽きたときは何も書かない
pub fn default_window(user: &mut User, thread: ThreadId) -> Result<Option<Hwnd>, kome::Resource> {
    if let Some(own) = user.ime_windows.of.get(&thread) {
        return Ok(Some(own.default));
    }
    if !user.windows.values().any(|window| window.thread == thread) {
        return Ok(None);
    }
    let own = user.take_hwnd().ok_or(kome::Resource::HostMemory)?;
    user.ime_windows.of.insert(thread, Pair { default: own, text: None, closed: false });
    Ok(Some(own))
}

/// スレッド `thread` の、列挙の終わりに来る IME のウィンドウ (次に来るものが最初)。
///
/// 日本語版 Windows (808、guest/wizlong.ja-golden と guest/wizlist.ja-golden) では、見えず止まっているウィンドウが二つ来る。
/// 英語版 (guest/enumthread.golden) では既定の IME のウィンドウだけ。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `Limit`
/// - 後: スレッドにウィンドウがあれば既定の IME のウィンドウと、`japanese` なら文字の入力のためのウィンドウ。無ければ空 @test(sake::wizard wizlong_matches_japanese_windows) @test(sake::guests enumthread::the_default_host_matches_windows)
/// - 失敗: 変えうる user — 二つ目のハンドルが尽きたときは、一つ目だけを取っている
pub(super) fn listed(user: &mut User, thread: ThreadId, japanese: bool) -> Result<Vec<Hwnd>, End> {
    let Some(own) = default_window(user, thread).map_err(End::Limit)? else { return Ok(Vec::new()) };
    if !japanese {
        return Ok(vec![own]);
    }
    let text = match user.ime_windows.of.get(&thread).and_then(|pair| pair.text) {
        Some(text) => text,
        None => user.take_hwnd().ok_or(End::Limit(kome::Resource::HostMemory))?,
    };
    if let Some(pair) = user.ime_windows.of.get_mut(&thread) {
        pair.text = Some(text);
    }
    Ok(vec![text, own])
}

/// `hwnd` が、測った使い方のできる既定の IME のウィンドウか。
///
/// # 契約
/// - 拒む: 他のスレッドのものか、文字の入力のためのウィンドウなら `Unsupported`
/// - 後: 呼んだスレッドの既定の IME のウィンドウなら真、既定の IME のウィンドウでなければ偽 @test(sake::guests immwnd::the_default_host_matches_windows)
pub(super) fn is_own(ctx: &Ctx<'_, '_, User>, hwnd: u32) -> Result<bool, End> {
    let own = &ctx.dll().ime_windows;
    let Some(owner) = own.owner(hwnd) else { return Ok(false) };
    if owner != ctx.thread() || own.of.get(&owner).is_none_or(|pair| pair.default.0 != hwnd) {
        return Err(unsupported(API, User32Case::ImeWindowOtherUse));
    }
    Ok(true)
}

/// 呼んだスレッドの既定の IME のウィンドウ `hwnd` を持つウィンドウ (スレッドの最初の一番上のウィンドウ、GetParent の答え)。
///
/// # 契約
/// - 拒む: [`is_own`] の拒むものなら `Unsupported`。`hwnd` が既定の IME のウィンドウでなければ `None`
/// - 後: 持ち主 @test(sake::guests dlgplain::the_default_host_matches_windows)
pub(super) fn holder(ctx: &Ctx<'_, '_, User>, hwnd: u32) -> Result<Option<Hwnd>, End> {
    Ok(if is_own(ctx, hwnd)? { ctx.dll().ime_owner(ctx.thread()) } else { None })
}

/// GetWindowLongW の答え。
///
/// # 契約
/// - 拒む: GWL_STYLE の他なら `Unsupported` (Windows で測っていない)
/// - 後: 様式 @test(sake::guests immwnd::the_default_host_matches_windows)
pub(super) fn long(index: u32) -> Result<Reply, End> {
    if index == super::longs::GWL_STYLE { Ok(Reply::Return(STYLE)) } else { Err(unsupported(API, User32Case::ImeWindowOtherUse)) }
}

/// SendMessageA と SendMessageW が、呼んだスレッドの既定の IME のウィンドウへ送ったときの答え。
///
/// # 契約
/// - 拒む: [`control`] の拒むメッセージなら `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: 状態の窓の開け閉めを覚え、最後のエラーを 0 にして 0 @test(sake::guests immwnd::the_default_host_matches_windows) @test(sake::guests imewnd::the_default_host_matches_windows) @test(sake::guests imewnd_matches_japanese_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(super) fn sent(ctx: &mut Ctx<'_, '_, User>, (message, wparam, lparam): (MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    let act = control(message.0, wparam.0, lparam.0).ok_or(unsupported(API, User32Case::ImeWindowOtherUse))?;
    let thread = ctx.thread();
    if let Some(pair) = ctx.dll_mut().ime_windows.of.get_mut(&thread) {
        pair.closed = act == StatusWindow::Close;
    }
    ctx.fail(WinError::SUCCESS, 0)
}

/// ゲストの作ったウィンドウの表に無いハンドル `hwnd` の最後のエラー。ERROR_INVALID_WINDOW_HANDLE を作るのはここだけ。
///
/// # 契約
/// - 拒む: 既定の IME のウィンドウと、引き継いだコンボボックスの開く一覧の番号 ([`super::inherited::refuse_list`]) なら `Unsupported` (その API で使うのを測っていない)
/// - 後: ERROR_INVALID_WINDOW_HANDLE @test(sake::guests immwnd::the_default_host_matches_windows) @test(sake::guests gdipgfx::the_default_host_matches_windows)
pub fn absent(user: &User, hwnd: u32) -> Result<WinError, End> {
    let known = Known { ime: &user.ime_windows, inherited: &user.inherited };
    sake_user32_core::stray::absent(&known, Hwnd(hwnd)).map_err(|case| unsupported(if case == User32Case::ComboListWindow { "ComboLBox" } else { API }, case))
}

/// 表に無いハンドルのうち、本当のウィンドウである番号を知る状態。
pub(crate) struct Known<'a> {
    /// 既定の IME のウィンドウ。
    pub(crate) ime: &'a ImeWindows,
    /// 引き継いだ部品。
    pub(crate) inherited: &'a BTreeMap<Hwnd, Inherited>,
}

impl Handles for Known<'_> {
    fn combo_list(&self, hwnd: Hwnd) -> bool {
        crate::inherited::lists(self.inherited, hwnd)
    }

    fn ime_window(&self, hwnd: Hwnd) -> bool {
        self.ime.owner(hwnd.0).is_some()
    }
}

/// 無いウィンドウに返す値。
#[derive(Clone, Copy, Debug)]
pub struct Answer(pub u32);

/// ゲストの作ったウィンドウの表に無いハンドル `hwnd` の答え。
///
/// # 契約
/// - 拒む: [`absent`] の拒むハンドルか、最後のエラーを書けなければ `End`
/// - 後: 最後のエラーを ERROR_INVALID_WINDOW_HANDLE にして `value` を返す答え @test(sake::guests immwnd::the_default_host_matches_windows) @test(sake::guests msgwide::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, Answer) -> Result<Reply, End>)]
pub fn missing(ctx: &mut Ctx<'_, '_, User>, hwnd: u32, Answer(value): Answer) -> Result<Reply, End> {
    let error = absent(ctx.dll(), hwnd)?;
    ctx.fail(error, value)
}

impl sake_user32_core::send::Windows for User {
    fn thread_of(&self, hwnd: Hwnd) -> Option<ThreadId> {
        self.window(hwnd.0).map(|window| window.thread)
    }
}

impl sake_user32_core::imedesk::Desk for User {
    fn focus(&self, thread: ThreadId) -> Option<Hwnd> {
        self.queues.get(&thread).and_then(|queue| queue.focus.hwnd())
    }

    fn association(&self, hwnd: Hwnd) -> Option<u32> {
        self.ime_contexts.get(&hwnd).copied()
    }

    fn associate(&mut self, hwnd: Hwnd, context: Option<u32>) {
        match context {
            Some(context) => self.ime_contexts.insert(hwnd, context),
            None => self.ime_contexts.remove(&hwnd),
        };
    }

    fn default_window(&mut self, thread: ThreadId) -> Result<Option<Hwnd>, kome::Resource> {
        default_window(self, thread)
    }

    fn stray(&self, hwnd: Hwnd) -> Result<WinError, User32Case> {
        sake_user32_core::stray::absent(&Known { ime: &self.ime_windows, inherited: &self.inherited }, hwnd)
    }
}

#[cfg(test)]
mod tests {
    use super::{User, WinError, absent, default_window};
    use sake_gdi32::windowed::WindowSurfaces;
    use crate::seat::tests::{rect, window};
    use crate::{Family, Hwnd};

    /// 表に無いハンドルのうち、既定の IME のウィンドウだけは、無いウィンドウの答えにせず止める。最後のウィンドウが無くなれば無い。
    #[test]
    fn a_default_window_is_not_missing_while_its_thread_has_windows() {
        let missing = |user: &User, hwnd: u32| absent(user, hwnd).ok() == Some(WinError::INVALID_WINDOW_HANDLE);
        let mut user = User::new(sake::run::Screen::Xga);
        let own = window(rect(0, 0, 10, 10), 0, Family::Top, Vec::new());
        let thread = own.thread;
        assert_eq!(default_window(&mut user, thread).ok(), Some(None));
        user.open(&mut WindowSurfaces::new(sake::run::Screen::Xga), Hwnd(2), own, crate::Role::Guest.into());
        let ime = default_window(&mut user, thread).ok().flatten().map_or(0, |hwnd| hwnd.0);
        assert!(ime != 0 && !missing(&user, ime) && missing(&user, 4));
        assert_eq!(user.forget(&mut WindowSurfaces::new(sake::run::Screen::Xga), Hwnd(2)), Some(Vec::new()));
        assert!(missing(&user, ime));
        assert_eq!(default_window(&mut user, thread).ok(), Some(None));
    }
}
