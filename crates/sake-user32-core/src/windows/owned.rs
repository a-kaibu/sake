//! 呼んだスレッドのウィンドウかの確かめ。

use kome::ThreadId;
use sake_winapi::args::Hwnd;

use super::Windows;
use crate::cases::User32Case;

impl Windows {
    /// `hwnd` がスレッド `thread` のウィンドウか確かめる。
    ///
    /// # Errors
    ///
    /// 無いウィンドウは `MissingWindow`、別のスレッドのウィンドウは `OtherThreadsWindow`。
    ///
    /// # 契約
    /// - 拒む: 無いウィンドウと別のスレッドのウィンドウ @test(only_the_threads_own_window_passes)
    pub fn owned_by_thread(&self, hwnd: Hwnd, thread: ThreadId) -> Result<(), User32Case> {
        let window = self.get(&hwnd).ok_or(User32Case::MissingWindow)?;
        if window.thread != thread {
            return Err(User32Case::OtherThreadsWindow);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_winapi::args::Hwnd;

    use crate::cases::User32Case;
    use crate::testing::{thread_of, windows_of};

    proptest! {
        #[test]
        fn only_the_threads_own_window_passes(owner in 1_u32..4, caller in 1_u32..4) {
            let windows = windows_of(&[(Hwnd(0x1_0000), owner)]);
            let expected = if owner == caller { Ok(()) } else { Err(User32Case::OtherThreadsWindow) };
            prop_assert_eq!(windows.owned_by_thread(Hwnd(0x1_0000), thread_of(caller)), expected);
            prop_assert_eq!(windows.owned_by_thread(Hwnd(0x2_0000), thread_of(caller)), Err(User32Case::MissingWindow));
        }
    }
}
