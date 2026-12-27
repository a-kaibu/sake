//! DPI ごとの寸法 (GetSystemMetricsForDpi・SystemParametersInfoForDpi・AdjustWindowRectExForDpi が使う値)。どの式も Windows
//! 実機 (guest/dpimetrics.golden) の DPI 1 から 480 と 640・768・960・1536・9600 の全ての値に合う。

use sake_num::{Absent, OrAbsent as _};

use super::minimum::{LARGER, UP_TO_480};

/// 倍率 100% の DPI (USER_DEFAULT_SCREEN_DPI)。
pub const SCREEN_DPI: u32 = 96;

/// 値を測った DPI。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dpi(u32);

impl Dpi {
    /// 倍率 100%。
    pub const SCREEN: Self = Self(SCREEN_DPI);

    /// `raw` が値を測った DPI なら、その DPI。
    #[must_use]
    pub fn measured(raw: u32) -> Option<Self> {
        let known = (1..=480).contains(&raw) || LARGER.iter().any(|&(dpi, _)| dpi == raw);
        known.then_some(Self(raw))
    }

    /// DPI の数。
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }

    /// 96 DPI の寸法 `value` をこの DPI に直した値 (MulDiv の丸め)。
    #[must_use]
    pub const fn scale(self, value: u32) -> u32 {
        value.saturating_mul(self.0).saturating_add(SCREEN_DPI / 2) / SCREEN_DPI
    }

    /// 倍率の段 (125% から 500% の 25% 刻み) の DPI か。段の外の DPI では、いくつかの寸法は 96 DPI の値のまま。
    #[must_use]
    pub const fn stepped(self) -> bool {
        self.0 >= 120 && self.0 <= 480 && self.0.is_multiple_of(24)
    }

    /// 段の DPI なら直した値、他は `value`。
    #[must_use]
    pub const fn scale_stepped(self, value: u32) -> u32 {
        if self.stepped() { self.scale(value) } else { value }
    }

    /// 題名の欄の高さ (SM_CYCAPTION)。
    #[must_use]
    pub fn caption(self) -> u32 {
        self.scale(22).saturating_add(1).max(18)
    }

    /// メニューの行の高さ (SM_CYMENU)。
    #[must_use]
    pub fn menu(self) -> u32 {
        self.scale(19).saturating_add(1).max(18)
    }

    /// 太い枠の無い、題名の欄のあるウィンドウの枠。
    #[must_use]
    pub fn captioned_frame(self) -> u32 {
        self.frame().saturating_add(self.padded_border())
    }

    /// SM_CXPADDEDBORDER。設定できる上限の 100 で止まる。
    fn padded_border(self) -> u32 {
        self.scale(4).min(100)
    }

    /// SM_CXSIZEFRAME。
    const fn frame(self) -> u32 {
        self.scale(1).saturating_add(3)
    }

    /// 題名の欄の釦の幅 (SM_CXSIZE)。
    #[must_use]
    pub fn caption_button(self) -> u32 {
        self.caption().saturating_sub(1).saturating_mul(28).saturating_add(8) / 17
    }

    /// カーソルの大きさ (SM_CXCURSOR)。
    const fn cursor(self) -> u32 {
        match self.0 {
            0..144 => 32,
            144..192 => 48,
            192..288 => 64,
            288..384 => 96,
            _ => 128,
        }
    }

    /// 71 番と 72 番の値 (段の DPI だけで変わる)。
    const fn menu_check(self) -> u32 {
        match self.0 {
            120 => 19,
            144 => 25,
            168 => 29,
            192 => 31,
            216 => 37,
            240 => 41,
            288 => 47,
            336 => 57,
            384 => 65,
            432 => 71,
            480 => 81,
            _ => 15,
        }
    }

    /// SM_CXMIN。
    fn minimum_width(self) -> u32 {
        let index = self.0.saturating_sub(1);
        let measured = match usize::try_from(index) {
            Ok(index) => UP_TO_480.get(index),
            Err(_) => None,
        };
        let larger = LARGER.iter().find(|&&(dpi, _)| dpi == self.0).map(|&(_, value)| value);
        let rest = measured.map(|&width| u32::from(width)).or_else(|| larger.map(u32::from)).absent(Absent::PastEnd, 0);
        self.caption().saturating_mul(3).saturating_add(rest)
    }

    /// GetSystemMetrics の番号 `index` の、この DPI の値。DPI で変わらない番号は `None`。
    ///
    /// # 契約
    /// - 後: DPI で変わる番号の値 @test(every_scaled_metric_matches_the_screen_values_at_96)
    #[must_use]
    pub fn metric(self, index: u32) -> Option<u32> {
        let value = match index {
            2 | 3 | 9 | 10 | 20 | 21 => self.scale(17).max(8),
            4 | 51 => self.caption(),
            31 | 52 | 53 => self.caption().saturating_sub(1),
            11 | 12 => self.scale(32),
            13 | 14 => self.cursor(),
            15 => self.menu(),
            55 => self.menu().saturating_sub(1),
            54 => self.scale(19).max(8),
            38 | 39 => self.scale(75),
            49 | 50 => self.0.saturating_add(1) / 6,
            32 | 33 => self.frame(),
            92 => self.padded_border(),
            29 | 35 => self.caption().saturating_add(self.captioned_frame().saturating_mul(2)),
            30 => self.caption_button(),
            71 | 72 => self.menu_check(),
            28 | 34 => self.minimum_width(),
            _ => return None,
        };
        Some(value)
    }
}
