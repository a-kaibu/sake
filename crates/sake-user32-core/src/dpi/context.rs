//! 意識の文脈の値。下の 4 ビットが意識の段、次の 4 ビットが版、その上の 16 ビットが DPI (段が画面ごとなら 0)。0x4000_0000 は
//! GDI の拡大つきの非対応、0x8000_0000 はプロセスの既定を引き継いでいる印。

use sake_save::Save;

use super::metrics::SCREEN_DPI;

/// 引き継いでいる印。
const INHERITED: u32 = 0x8000_0000;
/// GDI の拡大つきの印。
const GDI_SCALED: u32 = 0x4000_0000;
/// 値の置き場の無いビット。
const RESERVED: u32 = 0x3F00_0000;

/// 有効な意識の文脈。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Context(u32);

/// 意識の段 (DPI_AWARENESS)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// 非対応。
    Unaware,
    /// 主な画面の DPI を意識する。
    System,
    /// 画面ごとの DPI を意識する。
    PerMonitor,
}

impl Level {
    /// DPI_AWARENESS の値。
    #[must_use]
    pub const fn value(self) -> u32 {
        match self {
            Self::Unaware => 0,
            Self::System => 1,
            Self::PerMonitor => 2,
        }
    }
}

impl Context {
    /// 非対応。
    pub const UNAWARE: Self = Self(0x6010);
    /// 主な画面の DPI を意識する。
    pub const SYSTEM: Self = Self(0x6011);
    /// 画面ごと (版 1)。
    pub const PER_MONITOR: Self = Self(0x12);
    /// 画面ごと (版 2)。
    pub const PER_MONITOR_V2: Self = Self(0x22);
    /// GDI の拡大つきの非対応。
    pub const GDI_SCALED: Self = Self(0x4000_6010);

    /// 値 `raw` の指す文脈。疑似ハンドル (-1 から -5) は、それが表す文脈。無効な値は `None`。
    ///
    /// # 契約
    /// - 後: 疑似ハンドルと有効な値の文脈 @test(the_pseudo_handles_name_the_five_contexts)
    #[must_use]
    pub const fn of(raw: u32) -> Option<Self> {
        match raw {
            0xFFFF_FFFF => Some(Self::UNAWARE),
            0xFFFF_FFFE => Some(Self::SYSTEM),
            0xFFFF_FFFD => Some(Self::PER_MONITOR),
            0xFFFF_FFFC => Some(Self::PER_MONITOR_V2),
            0xFFFF_FFFB => Some(Self::GDI_SCALED),
            _ => Self::real(raw),
        }
    }

    /// 疑似ハンドルでない値の文脈。
    const fn real(raw: u32) -> Option<Self> {
        let dpi = (raw >> 8) & 0xFFFF;
        let gdi = raw & GDI_SCALED != 0;
        let known = raw & RESERVED == 0
            && match (raw & 0xFF, dpi) {
                (0x10, SCREEN_DPI) => true,
                (0x11, 1..) => !gdi,
                (0x12 | 0x22, 0) => !gdi,
                _ => false,
            };
        if known { Some(Self(raw)) } else { None }
    }

    /// ゲストが受け取る値。
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }

    /// 引き継いでいる印を付けた値。
    #[must_use]
    pub const fn inherited(self) -> u32 {
        self.0 | INHERITED
    }

    /// 引き継いでいる印があるか。
    #[must_use]
    pub const fn is_inherited(self) -> bool {
        self.0 & INHERITED != 0
    }

    /// 引き継いでいる印を外した文脈。
    #[must_use]
    pub const fn plain(self) -> Self {
        Self(self.0 & !INHERITED)
    }

    /// 意識の段。
    #[must_use]
    pub const fn level(self) -> Level {
        match self.0 & 0xF {
            0 => Level::Unaware,
            1 => Level::System,
            _ => Level::PerMonitor,
        }
    }

    /// GetDpiFromDpiAwarenessContext の答え (画面ごとの文脈は 0)。
    #[must_use]
    pub const fn dpi(self) -> u32 {
        (self.0 >> 8) & 0xFFFF
    }

    /// 同じ意識か (引き継いでいる印は比べない)。
    ///
    /// # 契約
    /// - 後: 印を除いた値が同じなら真 @test(equality_ignores_only_the_inherited_mark)
    #[must_use]
    pub const fn same(self, other: Self) -> bool {
        self.plain().0 == other.plain().0
    }
}
