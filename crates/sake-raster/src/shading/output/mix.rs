//! 描く先との混ぜの重みと結び方。

use super::*;

/// 混ぜる係数 (D3D11_BLEND の番号、二つ目の色の元は除く)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Weight {
    /// 0。
    #[save(1)]
    Zero,
    /// 1。
    #[save(2)]
    One,
    /// 元の色か、1 からの残り。
    #[save(3)]
    Source(#[save(1)] bool),
    /// 元のアルファか、1 からの残り。
    #[save(4)]
    SourceAlpha(#[save(1)] bool),
    /// 先のアルファか、1 からの残り。
    #[save(5)]
    TargetAlpha(#[save(1)] bool),
    /// 先の色か、1 からの残り。
    #[save(6)]
    Target(#[save(1)] bool),
    /// 元のアルファと先の残りの小さい方 (アルファは 1)。
    #[save(7)]
    Saturated,
    /// 渡した係数か、1 からの残り。
    #[save(8)]
    Given(#[save(1)] bool),
}

impl Weight {
    /// 番号 `word` の係数。
    ///
    /// # 契約
    /// - 拒む: 無い番号と二つ目の色なら `None`
    /// - 後: D3D11_BLEND の番号の係数 @test(blend_words_are_the_measured_ones)
    #[must_use]
    pub const fn of(word: u32) -> Option<Self> {
        Some(match word {
            1 => Weight::Zero,
            2 => Weight::One,
            3 => Weight::Source(false),
            4 => Weight::Source(true),
            5 => Weight::SourceAlpha(false),
            6 => Weight::SourceAlpha(true),
            7 => Weight::TargetAlpha(false),
            8 => Weight::TargetAlpha(true),
            9 => Weight::Target(false),
            10 => Weight::Target(true),
            11 => Weight::Saturated,
            14 => Weight::Given(false),
            15 => Weight::Given(true),
            _ => return None,
        })
    }

    /// アルファの要素での係数。
    ///
    /// # 契約
    /// - 後: 色の係数はアルファの係数、他はそのまま @test(uneven_mixes_keep_the_fraction)
    pub(super) const fn alone(self) -> Self {
        match self {
            Weight::Source(rest) => Weight::SourceAlpha(rest),
            Weight::Target(rest) => Weight::TargetAlpha(rest),
            Weight::Zero | Weight::One | Weight::SourceAlpha(_) | Weight::TargetAlpha(_) | Weight::Saturated | Weight::Given(_) => self,
        }
    }

    /// 要素 `part` の、1 を全てとする係数。
    ///
    /// # 契約
    /// - 後: Direct3D の係数の式の値 @test(uneven_mixes_keep_the_fraction) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    pub(super) fn share(self, part: usize, source: &Four<f32>, target: &Four<f32>, given: &Four<f32>) -> f32 {
        let pick = |of: &Four<f32>, part: usize| of.get(part).copied().absent(Absent::PastEnd, 0.0);
        let (share, rest) = match self {
            Weight::Zero => (0.0, false),
            Weight::One => (1.0, false),
            Weight::Source(rest) => (pick(source, part), rest),
            Weight::SourceAlpha(rest) => (pick(source, 3), rest),
            Weight::TargetAlpha(rest) => (pick(target, 3), rest),
            Weight::Target(rest) => (pick(target, part), rest),
            Weight::Saturated if part == 3 => (1.0, false),
            Weight::Saturated => (pick(source, 3).min(1.0 - pick(target, 3)), false),
            Weight::Given(rest) => (pick(given, part), rest),
        };
        if rest { 1.0 - share } else { share }
    }

    /// 要素 `part` の値 `value` に、係数を掛けたもの (値の 1 が 256)。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の積の上の 16 ビット @test(blend_words_are_the_measured_ones) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    pub(super) fn times(self, value: u8, part: usize, source: Four<u8>, target: Four<u8>, given: Four<u8>) -> u16 {
        let pick = |of: Four<u8>, part: usize| of.get(part).copied().absent(Absent::PastEnd, 0);
        let (share, rest) = match self {
            Weight::Zero => return 0,
            Weight::One => return u16::from_le_bytes([0, value]),
            Weight::Source(rest) => (pick(source, part), rest),
            Weight::SourceAlpha(rest) => (pick(source, 3), rest),
            Weight::TargetAlpha(rest) => (pick(target, 3), rest),
            Weight::Target(rest) => (pick(target, part), rest),
            Weight::Saturated if part == 3 => return u16::from_le_bytes([0, value]),
            Weight::Saturated => (pick(source, 3).min(!pick(target, 3)), false),
            Weight::Given(rest) => (pick(given, part), rest),
        };
        let share = if rest { !share } else { share };
        // 256 倍と 257 倍の積の上の 16 ビット。
        let product = u16::from(value).wrapping_mul(u16::from(share));
        product.wrapping_add(product >> 8)
    }
}

/// 混ぜる演算 (D3D11_BLEND_OP)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Join {
    /// 和。
    #[save(1)]
    Add,
    /// 元から先を引く。
    #[save(2)]
    Subtract,
    /// 先から元を引く。
    #[save(3)]
    Reverse,
    /// 係数の無い、小さい方。
    #[save(4)]
    Min,
    /// 係数の無い、大きい方。
    #[save(5)]
    Max,
}

impl Join {
    /// 番号 `word` の演算。
    ///
    /// # 契約
    /// - 拒む: 1 から 5 でなければ `None`
    /// - 後: D3D11_BLEND_OP の番号の演算 @test(blend_words_are_the_measured_ones)
    #[must_use]
    pub const fn of(word: u32) -> Option<Self> {
        Some(match word {
            1 => Join::Add,
            2 => Join::Subtract,
            3 => Join::Reverse,
            4 => Join::Min,
            5 => Join::Max,
            _ => return None,
        })
    }
}

/// 色かアルファの混ぜ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Mix {
    /// 元の係数。
    #[save(1)]
    pub source: Weight,
    /// 先の係数。
    #[save(2)]
    pub target: Weight,
    /// 演算。
    #[save(3)]
    pub join: Join,
}

impl Mix {
    /// 色のこの混ぜ方とアルファの `alpha` が一つの式で、飽和の係数が無いか。
    ///
    /// # 契約
    /// - 後: アルファの要素での係数と演算が同じで、飽和の係数を使わなければ `true` @test(uneven_mixes_keep_the_fraction)
    pub(super) fn even(self, alpha: Mix) -> bool {
        let sides = [self.source, self.target];
        self.join == alpha.join && sides.map(Weight::alone) == [alpha.source, alpha.target].map(Weight::alone) && !sides.contains(&Weight::Saturated)
    }
}
