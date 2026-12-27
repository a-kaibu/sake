//! 画面を操作する呼ぶ側が、走っている `Process` に使う口。

use kome::Instant;
use sake_num::{Absent, OrAbsent as _};
use sake_scene::Scene;

use super::Process;
use crate::calls::{Messaging, Refused};

impl Process {
    /// 画面を操作する呼ぶ側がいることにする。起動の後の `run` は `Waiting` で操作を待つ。AppKit を読み込まない
    /// プログラムは変わらない。
    pub const fn interact(&mut self) {
        if let Some(messaging) = self.libc.messaging_mut() {
            messaging.interact();
        }
    }

    /// 今の画面の木。
    #[must_use]
    pub fn scene(&self) -> Scene {
        self.libc.messaging().map(Messaging::scene).absent_default(Absent::Omitted)
    }

    /// 操作を待っている間に、次に起こすものがある時刻 (タイマー)。
    #[must_use]
    pub fn deadline(&self) -> Option<Instant> {
        self.libc.messaging().and_then(Messaging::deadline)
    }

    /// 画面の木の番号 `serial` の部品を押す。
    ///
    /// # Errors
    ///
    /// 押せる部品でない。
    pub fn press(&mut self, serial: u32) -> Result<(), Refused> {
        self.libc.messaging_mut().ok_or(Refused::NotPressable)?.press(serial)
    }

    /// 開いたメニューの、区切りを除いて上から `index` 番目の項目を押す。
    ///
    /// # Errors
    ///
    /// 開いたメニューか、その項目が無い。
    pub fn choose_menu(&mut self, index: u32) -> Result<(), Refused> {
        self.libc.messaging_mut().ok_or(Refused::NotPressable)?.choose_menu(index)
    }

    /// 入力先の欄に `units` を打つ。
    ///
    /// # Errors
    ///
    /// 入力先が無いか、打った文字の入る所が分からない。
    pub fn type_text(&mut self, units: &[u16]) -> Result<(), Refused> {
        self.libc.messaging_mut().ok_or(Refused::NoFocus)?.type_text(units)
    }

    /// 画面の木の番号 `serial` の欄の中身を `units` で置き換える。
    ///
    /// # Errors
    ///
    /// 欄でない。
    pub fn set_value(&mut self, serial: u32, units: &[u16]) -> Result<(), Refused> {
        self.libc.messaging_mut().ok_or(Refused::NotEditable)?.set_value(serial, units)
    }
}
