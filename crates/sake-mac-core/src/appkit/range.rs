//! 範囲を持つ部品 (`NSSlider`・`NSProgressIndicator`・`NSLevelIndicator`) の値の決まり。
//!
//! どれも macOS 26 の記録 (`guest/mac/golden/appkit-slider.stdout`、`appkit-level.stdout`)。

use crate::format::{Arguments, Unformatted, format};

/// 有限の倍精度の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Amount(u64);

impl Amount {
    /// 0。
    pub const ZERO: Self = Self(0);
    /// 5 (`NSLevelIndicator` の初めの上端)。
    pub const FIVE: Self = Self(0x4014_0000_0000_0000);
    /// 1 (`NSSlider` の初めの上端)。
    pub const ONE: Self = Self(0x3FF0_0000_0000_0000);
    /// 100 (`NSProgressIndicator` の初めの上端)。
    pub const HUNDRED: Self = Self(0x4059_0000_0000_0000);

    /// `value`。無限大と非数の扱いは測っていないので `None`。
    ///
    /// # 契約
    /// - 後: 有限の数だけ @test(sake-mac-core appkit::range::tests::a_slider_stays_between_its_ends)
    #[must_use]
    pub const fn new(value: f64) -> Option<Self> {
        if value.is_finite() { Some(Self(value.to_bits())) } else { None }
    }

    /// 数。
    #[must_use]
    pub const fn get(self) -> f64 {
        f64::from_bits(self.0)
    }

    /// 倍精度のビット。
    #[must_use]
    pub const fn bits(self) -> u64 {
        self.0
    }
}

/// `%g` で書く一つの数。
struct One(Option<u64>);

impl Arguments for One {
    fn integer(&mut self) -> Option<u64> {
        None
    }

    fn double(&mut self) -> Option<u64> {
        self.0.take()
    }

    fn string(&mut self, _: u64, _: usize) -> Option<Vec<u8>> {
        None
    }

    fn object(&mut self, _: u64) -> Option<Vec<u8>> {
        None
    }
}

impl Amount {
    /// `stringValue` と画面の木の文字 (`%g`)。
    ///
    /// # 契約
    /// - 後: macOS の記録と同じ文字 @test(sake-mac-core appkit::range::tests::a_number_is_written_as_on_macos)
    #[must_use]
    pub fn written(self) -> Vec<u16> {
        match format(b"%g", &mut One(Some(self.0))) {
            Ok(text) => text.bytes.iter().map(|byte| u16::from(*byte)).collect(),
            // (有限の数の `%g` は短く、指定も引数も足りる)
            Err(Unformatted::Directive | Unformatted::Argument | Unformatted::Long) => Vec::new(),
        }
    }

    /// `intValue`: 0 の方へ切り捨てた数。32 ビットに入らない数は測っていないので `None`。
    ///
    /// # 契約
    /// - 後: 小数を落とした数 @test(sake-mac-core appkit::range::tests::a_number_is_written_as_on_macos)
    #[must_use]
    pub fn whole(self) -> Option<i32> {
        // (`-0.5` の切り捨ては `-0` で、数としては 0)
        format!("{:.0}", self.get().trunc() + 0.0).parse().ok()
    }
}

/// 値を範囲に入れる。下端が上端を超えているときは下端。
const fn clamped(value: f64, ends: Ends) -> f64 {
    let under = if value > ends.high.get() { ends.high.get() } else { value };
    if under < ends.low.get() { ends.low.get() } else { under }
}

/// 範囲の両端。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ends {
    /// 下端。
    pub low: Amount,
    /// 上端。
    pub high: Amount,
}

/// `NSSlider` の値と目盛り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slider {
    ends: Ends,
    value: Amount,
    ticks: u32,
    only_ticks: bool,
}

impl Default for Slider {
    fn default() -> Self {
        Self { ends: Ends { low: Amount::ZERO, high: Amount::ONE }, value: Amount::ZERO, ticks: 0, only_ticks: false }
    }
}

impl Slider {
    /// `doubleValue`。
    #[must_use]
    pub const fn value(self) -> Amount {
        self.value
    }

    /// `minValue` と `maxValue`。
    #[must_use]
    pub const fn ends(self) -> Ends {
        self.ends
    }

    /// `numberOfTickMarks`。
    #[must_use]
    pub const fn ticks(self) -> u32 {
        self.ticks
    }

    /// 目盛りの所だけに吸い付かせた値。目盛りが無いか、吸い付かせないなら `value` のまま。端が逆の目盛りは測っていないので
    /// `None`。
    fn snapped(self, value: f64) -> Option<Amount> {
        if !self.only_ticks || self.ticks == 0 {
            return Amount::new(value);
        }
        let (low, high) = (self.ends.low.get(), self.ends.high.get());
        if high < low {
            return None;
        }
        let Some(gaps) = self.ticks.checked_sub(1).filter(|gaps| *gaps > 0) else { return Amount::new(f64::midpoint(low, high)) };
        let step = (high - low) / f64::from(gaps);
        if step <= 0.0 {
            return Amount::new(low);
        }
        let below = ((value - low) / step).floor().clamp(0.0, f64::from(gaps));
        let (under, over) = (low + below * step, low + (below + 1.0).min(f64::from(gaps)) * step);
        // (ちょうど中ほどは下の目盛り)
        Amount::new(if over - value < value - under { over } else { under })
    }

    /// `setDoubleValue:`: 範囲に入れて、目盛りに吸い付かせる。
    ///
    /// # 契約
    /// - 後: 両端の間の値 @test(sake-mac-core appkit::range::tests::a_slider_stays_between_its_ends)
    #[must_use]
    pub fn set(self, value: Amount) -> Option<Self> {
        let value = self.snapped(clamped(value.get(), self.ends))?;
        Some(Self { value, ..self })
    }

    /// `setMinValue:` と `setMaxValue:`: 値は範囲に入れるが、目盛りには吸い付かせない。
    ///
    /// # 契約
    /// - 後: 値は新しい範囲の中 @test(sake-mac-core appkit::range::tests::a_slider_stays_between_its_ends)
    #[must_use]
    pub const fn with_ends(self, ends: Ends) -> Option<Self> {
        match Amount::new(clamped(self.value.get(), ends)) {
            Some(value) => Some(Self { ends, value, ..self }),
            None => None,
        }
    }

    /// `setNumberOfTickMarks:`。
    ///
    /// # 契約
    /// - 後: 目盛りの所だけなら値は目盛りの上 @test(sake-mac-core appkit::range::tests::a_ticked_slider_rests_on_a_tick)
    #[must_use]
    pub fn with_ticks(self, ticks: u32) -> Option<Self> {
        let next = Self { ticks, ..self };
        next.set(next.value)
    }

    /// `setAllowsTickMarkValuesOnly:`。
    ///
    /// # 契約
    /// - 後: 目盛りの所だけなら値は目盛りの上 @test(sake-mac-core appkit::range::tests::a_ticked_slider_rests_on_a_tick)
    #[must_use]
    pub fn with_only_ticks(self, only_ticks: bool) -> Option<Self> {
        let next = Self { only_ticks, ..self };
        next.set(next.value)
    }
}

/// `NSProgressIndicator` の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bar {
    ends: Ends,
    value: Amount,
    /// どこまで進んだか分からない形か (初めはそう)。
    pub indeterminate: bool,
}

impl Default for Bar {
    fn default() -> Self {
        Self { ends: Ends { low: Amount::ZERO, high: Amount::HUNDRED }, value: Amount::ZERO, indeterminate: true }
    }
}

impl Bar {
    /// `doubleValue`。
    #[must_use]
    pub const fn value(self) -> Amount {
        self.value
    }

    /// `minValue` と `maxValue`。
    #[must_use]
    pub const fn ends(self) -> Ends {
        self.ends
    }

    /// `setDoubleValue:`: 範囲に入れる。
    ///
    /// # 契約
    /// - 後: 両端の間の値 @test(sake-mac-core appkit::range::tests::a_bar_is_clamped_only_when_its_value_is_set)
    #[must_use]
    pub const fn set(self, value: Amount) -> Option<Self> {
        match Amount::new(clamped(value.get(), self.ends)) {
            Some(value) => Some(Self { value, ..self }),
            None => None,
        }
    }

    /// `incrementBy:`。
    ///
    /// # 契約
    /// - 後: 足してから範囲に入れた値 @test(sake-mac-core appkit::range::tests::a_bar_is_clamped_only_when_its_value_is_set)
    #[must_use]
    pub fn increment(self, by: Amount) -> Option<Self> {
        self.set(Amount::new(self.value.get() + by.get())?)
    }

    /// `setMinValue:` と `setMaxValue:`: 値は変わらない。
    ///
    /// # 契約
    /// - 後: 値はそのまま @test(sake-mac-core appkit::range::tests::a_bar_is_clamped_only_when_its_value_is_set)
    #[must_use]
    pub const fn with_ends(self, ends: Ends) -> Self {
        Self { ends, ..self }
    }
}

/// `NSLevelIndicatorStyle`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LevelStyle {
    /// 関連の強さ。
    Relevancy,
    /// 切れ目の無い容量。
    Continuous,
    /// 区切りのある容量 (初めの形)。
    Discrete,
    /// 星の評価。
    Rating,
}

impl LevelStyle {
    /// すべての形。並びは `NSLevelIndicatorStyle` の番号の順。
    const ALL: [Self; 4] = [Self::Relevancy, Self::Continuous, Self::Discrete, Self::Rating];

    /// 番号の形。測っていない番号は `None`。
    ///
    /// # 契約
    /// - 後: 番号は `number` に戻る @test(sake-mac-core appkit::range::tests::a_level_keeps_the_value_it_is_given)
    #[must_use]
    pub fn from_number(number: u64) -> Option<Self> {
        Self::ALL.into_iter().find(|style| style.number() == number)
    }

    /// `levelIndicatorStyle` の番号。
    #[must_use]
    pub const fn number(self) -> u64 {
        match self {
            Self::Relevancy => 0,
            Self::Continuous => 1,
            Self::Discrete => 2,
            Self::Rating => 3,
        }
    }
}

/// `NSLevelIndicator` の値。スライダーや棒と違い、値は範囲に入れない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Level {
    /// 形。値と範囲には関わらない。
    pub style: LevelStyle,
    /// `minValue` と `maxValue`。下端が上端を超えていてもそのまま持つ。
    pub ends: Ends,
    /// `doubleValue`。範囲の外もそのまま持つ。
    pub value: Amount,
}

impl Default for Level {
    fn default() -> Self {
        Self { style: LevelStyle::Discrete, ends: Ends { low: Amount::ZERO, high: Amount::FIVE }, value: Amount::ZERO }
    }
}

#[cfg(test)]
mod tests;
