//! 装置に据えた状態の形。
//!
//! キーボードとマウスの決まった形式 (`c_dfDIKeyboard`・`c_dfDIMouse`) と、その他の自作の形式 ([`super::custom`])。軸を一つだけの
//! 二つの形は、前の版の保存にある。

use sake_save::Save;
use super::{keyboard, mouse};

/// マウスの軸。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Axis {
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
pub enum Place {
    /// 4 バイトの状態の全体。
    #[save(1)]
    Whole,
    /// 8 バイトの状態の後ろの 4 バイト。前の 4 バイトは 0。
    #[save(2)]
    Late,
}

/// 状態の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Layout {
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
    /// 自作の形式。
    #[save(5)]
    Custom {
        /// 装置の DLL が持つ形式の表の中の番号。
        #[save(1)]
        number: u32,
        /// 状態のバイト数 (dwDataSize)。
        #[save(2)]
        size: u32,
    },
}

impl Layout {
    /// 状態のバイト数。
    ///
    /// # 契約
    /// - 後: 形式の dwDataSize @test(sake::guests dinputwheel::the_default_host_matches_windows)
    #[must_use]
    pub const fn size(self) -> u32 {
        match self {
            Layout::Keyboard => keyboard::STATE_LEN,
            Layout::Mouse => mouse::STATE_LEN,
            Layout::Axis(_, Place::Whole) | Layout::Nothing => 4,
            Layout::Axis(_, Place::Late) => 8,
            Layout::Custom { size, .. } => size,
        }
    }
}

/// 三つの軸の動き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moves {
    /// 右へ。
    pub x: i32,
    /// 下へ。
    pub y: i32,
    /// 前の回転。
    pub wheel: i32,
}

impl Axis {
    /// 動き `moved` のこの軸の量。
    ///
    /// # 契約
    /// - 後: X は右、Y は下、Wheel は前の回転の動き @test(sake::guests dinputwheel::the_default_host_matches_windows)
    #[must_use]
    pub const fn of(self, moved: Moves) -> i32 {
        match self {
            Axis::X => moved.x,
            Axis::Y => moved.y,
            Axis::Wheel => moved.wheel,
        }
    }
}
