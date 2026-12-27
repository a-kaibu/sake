//! マウスの動きの合計と押しているボタン: DirectInput の装置が読む、ウィンドウにもフォーカスにも依らないマウスの状態。
//!
//! 動きは合計で覚えるので、装置は最後に読んだときの合計を持つだけで、読んでからの動きを差で作れる (走査コードの
//! [`super::scans::Scans`] と同じ作り)。SetCursorPos はカーソルだけを動かし、ここには載らない (guest/dinput5.golden の cursor_pos)。

use sake_save::Save;
use super::Point;
use sake::host::Button;
pub use sake_user32_core::pointer::Travel;
use sake_user32_core::pointer::unaccelerated;

/// マウスの動きの合計と、左・右・中のボタンを押しているか。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Pointer {
    #[save(1)]
    travel: Travel,
    /// ホストのポインタの最後の位置 (ホストは位置だけを知らせるので、差が動きになる)。
    #[save(2)]
    at: Point,
    #[save(3)]
    buttons: [bool; 3],
    /// `travel` のうち、SendInput の絶対の位置の移動の分。DirectInput 8 の装置には届かない
    /// (guest/dinputformat.golden の both)。
    #[save(4, absent = Travel { x: 0, y: 0, wheel: 0 })]
    injected: Travel,
}

/// ある時点のマウスの動きの合計。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Moves {
    /// 全ての動き (dinput.dll の装置が読む)。
    #[save(1)]
    pub all: Travel,
    /// SendInput の絶対の位置の移動を除いた動き (dinput8.dll の装置が読む)。
    #[save(2)]
    pub device: Travel,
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
    /// `at` にあるホストのポインタの、動きもボタンの出来事も無い状態。
    ///
    /// # 契約
    /// - 後: 合計は 0、どのボタンも押していない。始めのホストの動きは `at` からの差 @kani(user_pointer_travel) @kani(user_pointer_buttons)
    #[must_use]
    pub const fn new(at: Point) -> Pointer {
        Pointer { travel: Travel { x: 0, y: 0, wheel: 0 }, at, buttons: [false; 3], injected: Travel { x: 0, y: 0, wheel: 0 } }
    }

    /// 今までの動きの合計。
    ///
    /// # 契約
    /// - 後: 今までの動きの合計 @kani(user_pointer_travel)
    #[must_use]
    pub const fn travel(&self) -> Travel {
        self.travel
    }

    /// 動きを足す。
    ///
    /// # 契約
    /// - 後: 合計に `more` を足す @kani(user_pointer_travel)
    pub const fn moved(&mut self, more: Travel) {
        self.travel = self.travel.and(more);
    }

    /// ホストのポインタが `to` へ動いた。
    ///
    /// # 契約
    /// - 後: 前の位置からの動き ([`Pointer::carried`]) を合計に足し、`to` を覚える @kani(user_pointer_travel)
    pub const fn host_moved(&mut self, to: Point) {
        let from = self.at;
        self.at = to;
        self.carried(from, to);
    }

    /// ポインタが `from` から `to` へ動いた。
    ///
    /// # 契約
    /// - 後: 軸ごとに、差の [`unaccelerated`] を合計に足す @test(sake::guests dinput5::the_default_host_matches_windows) @kani(user_pointer_travel)
    pub const fn carried(&mut self, from: Point, to: Point) {
        self.moved(Travel { x: unaccelerated(to.x.wrapping_sub(from.x)), y: unaccelerated(to.y.wrapping_sub(from.y)), wheel: 0 });
    }

    /// SendInput の絶対の位置の移動で、ポインタが `from` から `to` へ動いた。
    ///
    /// # 契約
    /// - 後: [`Pointer::carried`] と同じ動きを合計に足し、機器の合計 ([`Moves::device`]) は変えない @test(sake::guests dinputformat::the_default_host_matches_windows) @kani(user_pointer_travel)
    pub const fn placed(&mut self, from: Point, to: Point) {
        let before = self.travel;
        self.carried(from, to);
        self.injected = self.injected.and(self.travel.since(before));
    }

    /// 今の動きの合計。
    ///
    /// # 契約
    /// - 後: 全ての動きと、SendInput の絶対の位置の移動を除いた動き @kani(user_pointer_travel)
    #[must_use]
    pub const fn moves(&self) -> Moves {
        Moves { all: self.travel, device: self.travel.since(self.injected) }
    }

    /// ボタンの出来事を一つ覚える。
    ///
    /// # 契約
    /// - 後: そのボタンを押しているかは `down`。他のボタンは変えない @kani(user_pointer_buttons)
    pub fn press(&mut self, button: Button, down: bool) {
        if let Some(held) = self.buttons.get_mut(slot(button)) {
            *held = down;
        }
    }

    /// 左・右・中のボタンの状態 (取得の前から押しているものも含む。guest/dinput5.golden の held.state)。
    ///
    /// # 契約
    /// - 後: 押しているボタンが 0x80、他は 0 @test(sake::guests dinput5::the_default_host_matches_windows) @kani(user_pointer_buttons)
    #[must_use]
    pub fn buttons(&self) -> [u8; 3] {
        self.buttons.map(|held| if held { 0x80 } else { 0 })
    }
}
