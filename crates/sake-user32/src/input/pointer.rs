//! マウスの動きの合計と押しているボタン: DirectInput の装置が読む、ウィンドウにもフォーカスにも依らないマウスの状態。
//!
//! 動きは合計で覚えるので、装置は最後に読んだときの合計を持つだけで、読んでからの動きを差で作れる (走査コードの
//! [`super::scans::Scans`] と同じ作り)。SetCursorPos はカーソルだけを動かし、ここには載らない (guest/dinput5.golden の cursor_pos)。

use sake_save::Save;
use super::Point;
use sake::host::Button;

/// 動きの合計 (32 ビットで回る)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Travel {
    /// 右への動き。
    #[save(1)]
    pub x: i32,
    /// 下への動き。
    #[save(2)]
    pub y: i32,
    /// ホイールの前への回転 (一刻みが 120)。
    #[save(3)]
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

/// SPI_GETMOUSE の既定の一つ目の境目: 越えた動きをポインタの加速が倍にする。
const DOUBLED_ABOVE: u32 = 6;

/// dinput.dll の装置が読む、`moved` 画素の動き (加速が倍にした動きを元に戻す)。
///
/// # 契約
/// - 拒む: 無し
/// - 後: 大きさが 6 までの動きはそのまま、越えれば半分 (0 へ切り捨てる) @test(sake::guests dinput5::the_default_host_matches_windows) @kani(user_pointer_unaccelerated)
///
/// 篩型で絞らない: 動きはどの値でも (比べて割るだけ)
#[must_use]
pub const fn unaccelerated(moved: i32) -> i32 {
    if moved.unsigned_abs() > DOUBLED_ABOVE { moved / 2 } else { moved }
}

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
    /// - 変える: self
    pub const fn moved(&mut self, more: Travel) {
        self.travel = self.travel.and(more);
    }

    /// ホストのポインタが `to` へ動いた。
    ///
    /// # 契約
    /// - 後: 前の位置からの動き ([`Pointer::carried`]) を合計に足し、`to` を覚える @kani(user_pointer_travel)
    /// - 変える: self
    pub const fn host_moved(&mut self, to: Point) {
        let from = self.at;
        self.at = to;
        self.carried(from, to);
    }

    /// ポインタが `from` から `to` へ動いた。
    ///
    /// # 契約
    /// - 後: 軸ごとに、差の [`unaccelerated`] を合計に足す @test(sake::guests dinput5::the_default_host_matches_windows) @kani(user_pointer_travel)
    /// - 変える: self
    pub const fn carried(&mut self, from: Point, to: Point) {
        self.moved(Travel { x: unaccelerated(to.x.wrapping_sub(from.x)), y: unaccelerated(to.y.wrapping_sub(from.y)), wheel: 0 });
    }

    /// SendInput の絶対の位置の移動で、ポインタが `from` から `to` へ動いた。
    ///
    /// # 契約
    /// - 後: [`Pointer::carried`] と同じ動きを合計に足し、機器の合計 ([`Moves::device`]) は変えない @test(sake::guests dinputformat::the_default_host_matches_windows) @kani(user_pointer_travel)
    /// - 変える: self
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
    /// - 変える: self
    pub fn press(&mut self, button: Button, down: bool) {
        if let Some(held) = self.buttons.get_mut(slot(button)) {
            *held = down;
        }
    }

    /// 左・右・中のボタンの状態 (取得の前から押しているものも含む。guest/dinput5.golden の held.state)。
    ///
    /// # 契約
    /// - 後: 押しているボタンが 0x80、他は 0 @test(sake::guests dinput5::the_default_host_matches_windows) @kani(user_pointer_buttons)
    ///
    /// 篩型で絞らない: どのボタンの組でも (並べるだけ)
    #[must_use]
    pub fn buttons(&self) -> [u8; 3] {
        self.buttons.map(|held| if held { 0x80 } else { 0 })
    }
}

/// MOUSEEVENTF_ABSOLUTE の 0 から 65535 の座標 `at` の、長さ `extent` の画面の画素 (実機は小数を切り捨てる)。
///
/// # 契約
/// - 拒む: 0 から 65535 でない座標なら `None`
/// - 後: 画面を 65536 に分けた座標のある画素 @test(sake::guests dinput5::the_default_host_matches_windows) @kani(user_absolute_pixel)
///
/// 篩型で絞らない: 座標と長さはどの値でも (座標の範囲を確かめる)
#[must_use]
pub fn absolute_pixel(at: i32, extent: i32) -> Option<i32> {
    match at {
        0..=0xFFFF => i32::try_from(i64::from(at).wrapping_mul(i64::from(extent)) >> 16).ok(),
        _ => None,
    }
}
