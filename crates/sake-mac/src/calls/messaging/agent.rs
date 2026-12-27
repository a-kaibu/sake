//! 画面を操作する呼ぶ側が使う口。

use kome::Instant;
use sake_mac_core::appkit::views::Refused;
use sake_num::{Absent, OrAbsent as _};
use sake_scene::Scene;

use super::{Messaging, app};

impl Messaging {
    /// 画面を操作する呼ぶ側がいることにする。
    pub(crate) const fn interact(&mut self) {
        if let Some(app) = &mut self.app {
            app.interact();
        }
    }

    /// 今の画面の木。
    pub(crate) fn scene(&self) -> Scene {
        self.app.as_ref().map(app::App::scene).absent_default(Absent::Omitted)
    }

    /// 次に鳴るタイマーの時刻。
    pub(crate) fn deadline(&self) -> Option<Instant> {
        self.app.as_ref()?.deadline().map(Instant::from_nanos)
    }

    /// 番号 `serial` の部品を押す。
    pub(crate) fn press(&mut self, serial: u32) -> Result<(), Refused> {
        self.app.as_mut().ok_or(Refused::NotPressable)?.press(serial)
    }

    /// 開いたメニューの `index` 番目の項目を押す。
    pub(crate) fn choose_menu(&mut self, index: u32) -> Result<(), Refused> {
        self.app.as_mut().ok_or(Refused::NotPressable)?.choose_menu(index)
    }

    /// 番号 `serial` の欄の中身を置き換える。
    pub(crate) fn set_value(&mut self, serial: u32, units: &[u16]) -> Result<(), Refused> {
        self.app.as_mut().ok_or(Refused::NotEditable)?.set_value(serial, units)
    }

    /// 入力先の欄に打つ。
    pub(crate) fn type_text(&mut self, units: &[u16]) -> Result<(), Refused> {
        self.app.as_mut().ok_or(Refused::NoFocus)?.type_text(units)
    }
}
