//! 装置に据えた状態の形。
//!
//! キーボードとマウスの決まった形式 (`c_dfDIKeyboard`・`c_dfDIMouse`) と、その他の自作の形式 ([`super::custom`])。

use sake_save::Save;
use super::{keyboard, mouse};

/// マウスの軸。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Axis {
    /// 右への動き。
    X,
    /// 下への動き。
    Y,
    /// 前への回転。
    Wheel,
}

/// 状態の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Layout {
    /// `c_dfDIKeyboard`。
    Keyboard,
    /// `c_dfDIMouse`。
    Mouse,
    /// 自作の形式。
    Custom {
        /// 装置の DLL が持つ形式の表の中の番号。
        number: u32,
        /// 状態のバイト数 (dwDataSize)。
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
