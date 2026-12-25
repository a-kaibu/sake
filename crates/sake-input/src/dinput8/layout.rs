//! 装置に据えた状態の形。
//!
//! 知っている形は、キーボードとマウスの決まった形式 (`c_dfDIKeyboard`・`c_dfDIMouse`) と、マウスの軸を一つだけ読む自作の形式
//! (guest/dinputwheel.golden。体験版 9ecf の吉里吉里2 はホイールだけを 4 バイトで読む)。

use sake_save::Save;
use super::{keyboard, mouse};
use sake::win::user32::Travel;

/// マウスの軸。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Axis {
    /// 右への動き。
    #[save(1)]
    X,
    /// 下への動き。
    #[save(2)]
    Y,
    /// 前への回転。
    #[save(3)]
    Wheel,
}

/// 軸を一つだけ持つ状態の中の、軸の置き場。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Place {
    /// 4 バイトの状態の全体。
    #[save(1)]
    Whole,
    /// 8 バイトの状態の後ろの 4 バイト。前の 4 バイトは 0。
    #[save(2)]
    Late,
}

/// 状態の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Layout {
    /// `c_dfDIKeyboard`。
    #[save(1)]
    Keyboard,
    /// `c_dfDIMouse`。
    #[save(2)]
    Mouse,
    /// マウスの軸を一つだけ。
    #[save(3)]
    Axis(#[save(1)] Axis, #[save(2)] Place),
    /// マウスに無い、無くてもよいオブジェクトだけの 4 バイト (読むと何が書かれるかは測っていない)。
    #[save(4)]
    Nothing,
}

impl Layout {
    /// 状態のバイト数。
    ///
    /// # 契約
    /// - 後: 形式の dwDataSize @test(sake::guests dinputwheel::the_default_host_matches_windows) @kani(dinput_single_axis)
    ///
    /// 篩型で絞らない: 形を数に引くだけ
    pub(crate) const fn len(self) -> u32 {
        match self {
            Layout::Keyboard => keyboard::STATE_LEN,
            Layout::Mouse => mouse::STATE_LEN,
            Layout::Axis(_, Place::Whole) | Layout::Nothing => 4,
            Layout::Axis(_, Place::Late) => 8,
        }
    }
}

impl Axis {
    /// 動き `moved` のこの軸の量。
    ///
    /// # 契約
    /// - 後: X は右、Y は下、Wheel は前の回転の動き @test(sake::guests dinputwheel::the_default_host_matches_windows) @kani(dinput_single_axis)
    ///
    /// 篩型で絞らない: 動きはどの値でも (選ぶだけ)
    pub(crate) const fn of(self, moved: Travel) -> i32 {
        match self {
            Axis::X => moved.x,
            Axis::Y => moved.y,
            Axis::Wheel => moved.wheel,
        }
    }
}
