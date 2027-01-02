//! DirectInput の排他の取得 (DISCL_EXCLUSIVE): その装置の入力を普通のメッセージにせず、マウスではカーソルを隠して
//! ウィンドウの中央へ置き、やめると表示の数と位置を戻す。取得は、プロセスのその装置の生の入力の登録を置き換え、やめると登録は
//! 無くなる。取得の後にアプリが登録するか取り消すと、取り直すまで入力は DirectInput でなくアプリへ届き、装置の状態は 0 (Windows 実機 guest/dinputexcl.golden)。

use sake_input_core::dinput::queue::Listener;
use kome::ProcessId;
use sake_geom::Point;
use sake_ordered::BTreeMap;
use sake_user32_core::rawreg::{PAGE_GENERIC, Registrations, USAGE_KEYBOARD, USAGE_MOUSE};

use super::Hwnd;
use super::feeds::{Alarm, Grab};
use crate::User;

/// 排他のマウス一つにつき、表示の数を減らす回数。
const HIDES: i32 = 2;

/// プロセス `process` が、取得の後にキーボード (`keyboard`) かマウスの生の入力を登録か取り消しをしたか。
pub(super) fn replaced(inputs: &BTreeMap<ProcessId, Registrations>, keyboard: bool, process: ProcessId) -> bool {
    inputs.get(&process).is_some_and(|devices| devices.1.contains(&(PAGE_GENERIC, usage(keyboard))))
}

/// キーボード (`keyboard`) かマウスの生の入力の使い道。
const fn usage(keyboard: bool) -> u16 {
    if keyboard { USAGE_KEYBOARD } else { USAGE_MOUSE }
}

impl User {
    /// キーボード (`keyboard`) かマウスの入力を、排他の取得が普通のメッセージから取っているか。
    pub(super) fn grabbed(&self, keyboard: bool) -> bool {
        self.desktop.feeds.grabbed(keyboard, |process| replaced(&self.raw_inputs, keyboard, process))
    }

    /// プロセス `process` のキーボード (`keyboard`) かマウスの生の入力の登録を無くす。
    fn unregister(&mut self, keyboard: bool, process: ProcessId) {
        if let Some(devices) = self.raw_inputs.get_mut(&process) {
            devices.forget(usage(keyboard));
        }
    }

    /// 行き先 `number` の排他の取得が、アプリの生の入力の登録か取り消しで入力を受けなくなったか。
    ///
    /// # 契約
    /// - 後: 排他に取得していて、取得の後にそのプロセスが登録か取り消しをしたときだけ真 @test(sake::guests dinputexcl::the_default_host_matches_windows)
    #[must_use]
    pub fn detached(&self, number: u32) -> bool {
        self.desktop.feeds.grab_of(number).is_some_and(|(listener, grab)| replaced(&self.raw_inputs, listener == Listener::Keyboard, grab.process))
    }

    /// ウィンドウ `hwnd` が `now` 回目に活性でなくなった: 結び付いた排他の取得をやめ、取得を失う装置の立てるイベントを返す。
    ///
    /// # 契約
    /// - 後: `hwnd` の排他の取得はすぐにやめ、返すのは失う装置のイベント @test(sake::guests dinputexcl::the_default_host_matches_windows) @test(sake::guests dinputnotify::the_default_host_matches_windows)
    pub(crate) fn deactivate_feeds(&mut self, hwnd: Hwnd, now: u32) -> Vec<Alarm> {
        for number in self.desktop.feeds.grabbed_by(hwnd) {
            self.release_grab(number);
        }
        self.desktop.feeds.lost(hwnd, now)
    }

    /// 行き先 `number` を、プロセス `process` のウィンドウ `hwnd` の排他の取得にする。
    ///
    /// # 契約
    /// - 後: プロセスのその装置の生の入力の登録は無い。マウスなら、ウィンドウのスレッドの表示の数を 2 減らし、取得の前の位置を覚えて、カーソルをウィンドウの中央へ置く @test(sake::guests dinputexcl::the_default_host_matches_windows)
    pub fn grab(&mut self, number: u32, hwnd: Hwnd, process: ProcessId) {
        let Some((thread, frame)) = self.window(hwnd.0).map(|window| (window.thread, window.window)) else { return };
        let Some(listener) = self.desktop.feeds.take_grab(number, Grab { thread, process, before: self.desktop.cursor }) else { return };
        let keyboard = listener == Listener::Keyboard;
        self.unregister(keyboard, process);
        if keyboard {
            return;
        }
        let shown = self.cursors.shown_mut(thread);
        *shown = shown.wrapping_sub(HIDES);
        let centre = Point { x: i32::midpoint(frame.left, frame.right), y: i32::midpoint(frame.top, frame.bottom) };
        self.desktop.cursor = super::on_screen(self.desktop.screen(), centre.x, centre.y);
    }

    /// 行き先 `number` の排他の取得をやめる (していなければ何もしない)。
    ///
    /// # 契約
    /// - 後: プロセスのその装置の生の入力の登録は無い。マウスなら表示の数を 2 増やし、カーソルをその取得の前の位置へ戻して、排他のマウスが無ければ次の取り出しで WM_MOUSEMOVE を積む @test(sake::guests dinputexcl::the_default_host_matches_windows)
    pub fn release_grab(&mut self, number: u32) {
        let Some((listener, Grab { thread, process, before })) = self.desktop.feeds.give_grab(number) else { return };
        let keyboard = listener == Listener::Keyboard;
        self.unregister(keyboard, process);
        if keyboard {
            return;
        }
        let shown = self.cursors.shown_mut(thread);
        *shown = shown.wrapping_add(HIDES);
        self.desktop.cursor = before;
        if !self.grabbed(false) {
            super::late::at_once(self);
        }
    }
}
