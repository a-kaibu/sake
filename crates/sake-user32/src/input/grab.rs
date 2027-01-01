//! DirectInput の排他の取得 (DISCL_EXCLUSIVE): その装置の入力を普通のメッセージにせず、マウスではカーソルを隠して
//! ウィンドウの中央へ置き、やめると表示の数と位置を戻す (Windows 実機 guest/dinputexcl.golden)。

use sake_geom::Point;

use super::Hwnd;
use super::feeds::{Alarm, Listener};
use crate::User;

/// 排他のマウス一つにつき、表示の数を減らす回数。
const HIDES: i32 = 2;

impl User {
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

    /// 行き先 `number` を、ウィンドウ `hwnd` の排他の取得にする。
    ///
    /// # 契約
    /// - 後: マウスなら、ウィンドウのスレッドの表示の数を 2 減らし、最初の排他の取得の前の位置を覚えて、カーソルをウィンドウの中央へ置く @test(sake::guests dinputexcl::the_default_host_matches_windows)
    pub fn grab(&mut self, number: u32, hwnd: Hwnd) {
        let Some((thread, frame)) = self.window(hwnd.0).map(|window| (window.thread, window.window)) else { return };
        let Some(listener) = self.desktop.feeds.take_grab(number, thread) else { return };
        if listener == Listener::Keyboard {
            return;
        }
        let shown = self.cursors.shown_mut(thread);
        *shown = shown.wrapping_sub(HIDES);
        self.desktop.ungrabbed.get_or_insert(self.desktop.cursor);
        let centre = Point { x: i32::midpoint(frame.left, frame.right), y: i32::midpoint(frame.top, frame.bottom) };
        self.desktop.cursor = super::on_screen(self.desktop.screen, centre.x, centre.y);
    }

    /// 行き先 `number` の排他の取得をやめる (していなければ何もしない)。
    ///
    /// # 契約
    /// - 後: マウスなら表示の数を 2 増やし、排他のマウスが無くなればカーソルを取得の前の位置へ戻す @test(sake::guests dinputexcl::the_default_host_matches_windows)
    pub fn release_grab(&mut self, number: u32) {
        let Some((listener, thread)) = self.desktop.feeds.give_grab(number) else { return };
        if listener == Listener::Keyboard {
            return;
        }
        let shown = self.cursors.shown_mut(thread);
        *shown = shown.wrapping_add(HIDES);
        if !self.desktop.feeds.grabbed(false) && let Some(before) = self.desktop.ungrabbed.take() {
            self.desktop.cursor = before;
        }
    }
}
