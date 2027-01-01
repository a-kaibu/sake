//! スレッドの、活性・フォーカス・捕まえ・挿入点の欄 (user32 の `GetGUIThreadInfo`) と、活性にする所の一つの入口。
//! `GetLastActivePopup` の処理は [`sake_user32_core::lastpopup`]。
//!
//! Windows 実機 (guest/wininfo.golden・guest/guiinfo.golden・guest/lastpopup.golden・guest/threadinfo.golden) で測った規則:
//! - GetGUIThreadInfo は cbSize が 48 でないか、番号のスレッドが無いか、メッセージの列をまだ持たない
//!   別のスレッドなら、何も書かずに ERROR_INVALID_PARAMETER で FALSE。
//! - 挿入点の長方形は最後に置いた位置からの大きさで、0 の幅と高さは 1。挿入点が無ければ全て 0。
//! - 最後に活性だったウィンドウは、持ち主を辿った一番上のウィンドウだけが覚える。持たれるウィンドウは、さらに持つウィンドウが
//!   活性でも自分を返す。覚えたウィンドウが壊れればその持ち主に替わり、隠れただけでは変わらない。

use kome::ThreadId;

use sake::end::End;
use sake::win::api::Api;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use crate::seq::Words;
use sake::win::Env;
use super::{Message, TickCount};

use super::{Family, Hwnd};
use sake_user32_core::lastpopup::{self, get_last_active_popup};
use sake_user32_core::stray::Strays;
use sake_user32_core::caret::Caret;
use sake_user32_core::threadinfo::{self, Queued, Threads, get_gui_thread_info};

/// スレッドの欄の関数。
pub static APIS: [Api; 2] = [
    row!(User32, "GetGUIThreadInfo", narrow pure(thread_info) get_gui_thread_info, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetLastActivePopup", pure(last_popups) get_last_active_popup),
];

impl User {
    /// ウィンドウ `hwnd` を活性にする (`behind` なら前面は他のアプリのまま)。活性にする所は全てここを通る。
    ///
    /// # 契約
    /// - 後: 活性のウィンドウは `hwnd` で、`behind` なら前面でない。持ち主を辿った一番上のウィンドウの、最後に活性だったウィンドウも `hwnd` @test(sake::guests guiinfo::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut User, Hwnd, bool))]
    pub(super) fn activate(&mut self, hwnd: Hwnd, behind: bool) {
        let mut root = hwnd;
        while let Some(Family::Owned { owner }) = self.windows.get(&root).map(|window| window.family) {
            root = owner;
        }
        // 活性にしたウィンドウの持たれるウィンドウのすぐ上にいる IME のウィンドウは、そこに残る (guest/showowned.golden)。
        let mut held = self.desktop.ime_host.filter(|host| *host != hwnd).and_then(|host| self.windows.get(&host));
        let mut above = false;
        while let Some(Family::Owned { owner }) = held.map(|window| window.family) {
            above = above || owner == hwnd;
            held = self.windows.get(&owner);
        }
        if !above {
            self.desktop.ime_host = Some(hwnd);
        }
        let noted = self.desktop.popups.activated(root, hwnd);
        if behind {
            self.desktop.activation.activate_behind(noted);
        } else {
            self.desktop.activation.activate(noted);
        }
    }
}

impl Queued for User {
    fn queued(&self, thread: ThreadId) -> bool {
        self.queues.queued(thread)
    }
}

impl Threads for User {
    fn caret(&self, thread: ThreadId) -> Result<Caret, User32Case> {
        if self.blinks.contains_key(&thread) {
            return Err(User32Case::ControlCaret);
        }
        Ok(self.carets.of(thread))
    }
}

/// `GetGUIThreadInfo` の借りる状態。
fn thread_info<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> threadinfo::View<'a> {
    let (process, current) = (ctx.process(), ctx.thread());
    let (user, _, core, env) = ctx.layers();
    let user: &User = user;
    let activation = &user.desktop.activation;
    let guest = sake::win::step::Guest::new(env, process);
    threadinfo::View { ids: core, current, threads: user, windows: &user.windows, active: activation.active(), capture: user.desktop.capture, coming: activation.coming().is_some(), front: activation.foreground(), guest }
}

/// スレッド `thread` の列へ、今の時刻とカーソルの位置で、ウィンドウの無いメッセージを積む。列が無ければ作る。
///
/// # 契約
/// - 拒む: 列に積めなければ `End`
/// - 後: `thread` の列に積んだ @test(sake::guests waveopen::the_default_host_matches_windows)
pub fn post_to_thread(user: &mut User, env: &mut Env<'_>, thread: ThreadId, Words { message, wparam, lparam }: Words) -> Result<(), End> {
    let time = TickCount::at(env.kernel.now());
    let pt = user.desktop.cursor;
    crate::msg::post(user, env, thread, Message { hwnd: 0, message, wparam: u64::from(wparam), lparam: sake_user32_core::message::signed(lparam), time, pt })
}

/// GetLastActivePopup の借りる状態。
fn last_popups<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> lastpopup::View<'a> {
    let (user, _, _, _) = ctx.layers();
    let user: &User = user;
    let strays = Strays { combo: &user.inherited, ime: &user.ime_windows };
    lastpopup::View { windows: &user.windows, strays, popups: &user.desktop.popups }
}
