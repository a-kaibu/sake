//! 座標の写し方の種類。

use super::*;

/// マッピングモード。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Mode {
    /// MM_TEXT。
    Text,
    /// MM_LOMETRIC (0.1 mm)。
    LoMetric,
    /// MM_HIMETRIC (0.01 mm)。
    HiMetric,
    /// MM_LOENGLISH (0.01 インチ)。
    LoEnglish,
    /// MM_HIENGLISH (0.001 インチ)。
    HiEnglish,
    /// MM_TWIPS (1/1440 インチ)。
    Twips,
    /// MM_ISOTROPIC。
    Isotropic,
    /// MM_ANISOTROPIC。
    Anisotropic,
}

impl Mode {
    /// 番号 1 から 8 のモード。
    #[must_use]
    pub const fn new(number: u32) -> Option<Mode> {
        Some(match number {
            1 => Mode::Text,
            2 => Mode::LoMetric,
            3 => Mode::HiMetric,
            4 => Mode::LoEnglish,
            5 => Mode::HiEnglish,
            6 => Mode::Twips,
            7 => Mode::Isotropic,
            8 => Mode::Anisotropic,
            _ => return None,
        })
    }

    /// モードの番号。
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Mode::Text => 1,
            Mode::LoMetric => 2,
            Mode::HiMetric => 3,
            Mode::LoEnglish => 4,
            Mode::HiEnglish => 5,
            Mode::Twips => 6,
            Mode::Isotropic => 7,
            Mode::Anisotropic => 8,
        }
    }

    /// 切り替えたときに伸幅を画面の大きさから決めるモードの、画面の一インチに当たる論理の長さ。MM_ISOTROPIC は MM_LOMETRIC の
    /// 伸幅から始まる。伸幅を変えないモードと MM_TEXT なら `None`。
    pub(super) const fn per_inch(self) -> Option<i64> {
        match self {
            Mode::LoMetric | Mode::Isotropic => Some(254),
            Mode::HiMetric => Some(2540),
            Mode::LoEnglish => Some(100),
            Mode::HiEnglish => Some(1000),
            Mode::Twips => Some(1440),
            Mode::Text | Mode::Anisotropic => None,
        }
    }

    /// 伸幅をアプリが決めるモードか。
    #[must_use]
    pub const fn free(self) -> bool {
        matches!(self, Mode::Isotropic | Mode::Anisotropic)
    }
}

/// グラフィックスモード。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Graphics {
    /// GM_COMPATIBLE。
    Compatible,
    /// GM_ADVANCED。
    Advanced,
}

/// ウィンドウ (論理) かビューポート (装置) か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// ウィンドウ。
    Window,
    /// ビューポート。
    Viewport,
}

/// 点を 28.4 へ丸める向き。32 ビットの GDI は、同じ写像で二度目からの LPtoDP で 0 の側へ切り捨てる (GDI.MAP.ROUNDX86)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bits {
    /// 32 ビットのプログラム。
    Narrow,
    /// 64 ビットのプログラム。
    Wide,
}

/// ModifyWorldTransform の掛け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modify {
    /// MWT_IDENTITY。
    Reset,
    /// MWT_LEFTMULTIPLY。
    Before,
    /// MWT_RIGHTMULTIPLY。
    After,
}

/// Scale*ExtEx の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scaled {
    /// 成功。前の伸幅。
    Done(Size<i32>),
    /// 失敗して何も変えない。ウィンドウは前の伸幅を書かない。
    Refused,
}
