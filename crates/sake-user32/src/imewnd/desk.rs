//! imm32 の見る user32 の状態 ([`sake_user32_core::imedesk::Desk`])。

use super::ImeWindows;
use kome::ThreadId;
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::error::WinError;
use sake_user32_core::cases::User32Case;
use sake_user32_core::imedesk::Desk;
use sake_user32_core::send::Windows;
use sake_user32_core::stray::absent;

use super::{API, Known, default_window};
use crate::{Hwnd, User};

impl Windows for User {
    fn thread_of(&self, hwnd: Hwnd) -> Option<ThreadId> {
        self.window(hwnd.0).map(|window| window.thread)
    }
}

impl sake_user32_core::focus::Focused for User {
    fn focus(&self, thread: ThreadId) -> Option<Hwnd> {
        self.queues.get(&thread).and_then(|queue| queue.focus.hwnd())
    }
}

impl Desk for User {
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
        absent(&Known { ime: &self.ime_windows, inherited: &self.inherited }, hwnd)
    }
}

impl sake_user32_core::sending::ImeDefault for ImeWindows {
    fn default_window(&self, hwnd: Hwnd, thread: ThreadId) -> Result<bool, User32Case> {
        let Some(owner) = self.owner(hwnd.0) else { return Ok(false) };
        if owner != thread || self.of.get(&owner).is_none_or(|pair| pair.default != hwnd) {
            return Err(User32Case::ImeWindowOtherUse);
        }
        Ok(true)
    }
}

impl sake_winapi::device::Windowing for crate::User {
    fn absence(&self, handle: u32) -> Result<Option<sake_winapi::error::WinError>, sake_core::end::Case> {
        if self.window(handle).is_some() {
            return Ok(None);
        }
        let known = super::Known { ime: &self.ime_windows, inherited: &self.inherited };
        sake_user32_core::stray::absent(&known, crate::Hwnd(handle)).map(Some).map_err(Into::into)
    }
}

/// 表に無い本当のウィンドウを拒むときの、終わりに書く API。
pub(super) fn refused_as(case: User32Case) -> End {
    let api = if case == User32Case::ComboListWindow {
        "ComboLBox"
    } else if case == User32Case::ShellWindowOtherUse {
        "GetShellWindow"
    } else {
        API
    };
    unsupported(api, case)
}
