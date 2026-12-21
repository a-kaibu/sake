//! マウスの動きの合計とボタンの最後の出来事: DirectInput の装置が読む、ウィンドウにもフォーカスにも依らないマウスの状態。
//!
//! 動きは合計で覚えるので、装置は最後に読んだときの合計を持つだけで、読んでからの動きを差で作れる (走査コードの
//! [`super::scans::Scans`] と同じ作り)。SetCursorPos はカーソルだけを動かし、ここには載らない (guest/dinput5.golden の cursor_pos)。

use super::{Point, SCREEN};
use crate::host::Button;

/// 動きの合計 (32 ビットで回る)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Travel {
    /// 右への動き。
    pub x: i32,
    /// 下への動き。
    pub y: i32,
    /// ホイールの前への回転 (一刻みが 120)。
    pub wheel: i32,
}

impl Travel {
    /// `before` からこの合計までの動き。
    ///
    /// # 契約
    /// - 後: 軸ごとの差 (32 ビットで回る) @kani(user_pointer_travel)
    #[must_use]
    pub const fn since(self, before: Travel) -> Travel {
        Travel { x: self.x.wrapping_sub(before.x), y: self.y.wrapping_sub(before.y), wheel: self.wheel.wrapping_sub(before.wheel) }
    }

    /// この合計に `more` を足したもの。
    ///
    /// # 契約
    /// - 後: 軸ごとの和 (32 ビットで回る) @kani(user_pointer_travel)
    #[must_use]
    pub const fn and(self, more: Travel) -> Travel {
        Travel { x: self.x.wrapping_add(more.x), y: self.y.wrapping_add(more.y), wheel: self.wheel.wrapping_add(more.wheel) }
    }
}

/// 一つのボタンの最後の出来事。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Last {
    /// 押したか。
    down: bool,
    /// 出来事の通し番号 (1 から。0 はまだ無い)。
    at: u64,
}

/// マウスの動きの合計と、左・右・中のボタンの最後の出来事。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pointer {
    travel: Travel,
    /// ホストのポインタの最後の位置 (ホストは位置だけを知らせるので、差が動きになる)。
    at: Point,
    buttons: [Last; 3],
    events: u64,
}

impl Default for Pointer {
    fn default() -> Pointer {
        Pointer { travel: Travel::default(), at: Point { x: SCREEN.x / 2, y: SCREEN.y / 2 }, buttons: [Last::default(); 3], events: 0 }
    }
}

/// DIMOUSESTATE の中のボタンの番号。
///
/// # 契約
/// - 後: 左は 0、右は 1、中は 2 @kani(user_pointer_buttons)
#[flux_rs::spec(fn(Button) -> usize{v: v < 3})]
#[must_use]
pub const fn slot(button: Button) -> usize {
    match button {
        Button::Left => 0,
        Button::Right => 1,
        Button::Middle => 2,
    }
}

impl Pointer {
    /// 今までの動きの合計。
    ///
    /// # 契約
    /// - 後: 今までの動きの合計 @kani(user_pointer_travel)
    #[must_use]
    pub const fn travel(&self) -> Travel {
        self.travel
    }

    /// 今までのボタンの出来事の数。
    ///
    /// # 契約
    /// - 後: 今までの [`Pointer::press`] の数 @kani(user_pointer_buttons)
    ///
    /// 篩型で絞らない: 数はどの値でも (読むだけ)
    #[flux_rs::spec(fn(&Self) -> u64)]
    #[must_use]
    pub const fn events(&self) -> u64 {
        self.events
    }

    /// 動きを足す。
    ///
    /// # 契約
    /// - 後: 合計に `more` を足す @kani(user_pointer_travel)
    /// - 変える: self
    pub const fn moved(&mut self, more: Travel) {
        self.travel = self.travel.and(more);
    }

    /// ホストのポインタが `to` へ動いた。
    ///
    /// # 契約
    /// - 後: 前の位置からの差を合計に足し、`to` を覚える @kani(user_pointer_travel)
    /// - 変える: self
    pub const fn host_moved(&mut self, to: Point) {
        let from = self.at;
        self.at = to;
        self.moved(Travel { x: to.x.wrapping_sub(from.x), y: to.y.wrapping_sub(from.y), wheel: 0 });
    }

    /// ボタンの出来事を一つ覚える。
    ///
    /// # 契約
    /// - 後: 出来事の数は一つ増え、そのボタンの最後の出来事はこれ。他のボタンは変えない @kani(user_pointer_buttons)
    /// - 変える: self
    pub fn press(&mut self, button: Button, down: bool) {
        self.events = self.events.wrapping_add(1);
        if let Some(last) = self.buttons.get_mut(slot(button)) {
            *last = Last { down, at: self.events };
        }
    }

    /// `since` 個目の後の出来事だけを見た、左・右・中のボタンの状態。
    ///
    /// # 契約
    /// - 後: 最後の出来事が `since` 個目の後で押したものなら 0x80、他は 0 @kani(user_pointer_buttons)
    ///
    /// 篩型で絞らない: 数はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, u64) -> [u8; 3])]
    #[must_use]
    pub fn since(&self, since: u64) -> [u8; 3] {
        self.buttons.map(|last| if last.down && last.at > since { 0x80 } else { 0 })
    }
}
