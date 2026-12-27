//! `NSLevelIndicator` の値 (`guest/mac/golden/appkit-level.stdout`)。

use super::{Amount, Ends};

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
