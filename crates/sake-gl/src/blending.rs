//! OpenGL 2.x の混ぜ方 (glBlendEquation・glBlendFuncSeparate・glBlendColor)。ドライバーのある機械の OpenGL だけが持ち、
//! guest/gl2blend.golden で Windows の互換パックと比べる。仕様で決まる値だけを合わせる。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;

use crate::names::{DestFactor, SourceFactor, gl_enum};

gl_enum! {
    /// 描く色と面の色の合わせ方 (glBlendEquation)。
    Equation {
        /// 足す。
        Add = 0x8006,
        /// 小さい方。
        Min = 0x8007,
        /// 大きい方。
        Max = 0x8008,
        /// 描く色から面の色を引く。
        Subtract = 0x800a,
        /// 面の色から描く色を引く。
        ReverseSubtract = 0x800b,
    }
}

gl_enum! {
    /// 2.x の混ぜる係数。
    Weight {
        /// 0。
        Zero = 0,
        /// 1。
        One = 1,
        /// 描く色。
        SrcColor = 0x300,
        /// 1 から描く色を引いたもの。
        OneMinusSrcColor = 0x301,
        /// 描く色のアルファ。
        SrcAlpha = 0x302,
        /// 1 から描く色のアルファを引いたもの。
        OneMinusSrcAlpha = 0x303,
        /// 面のアルファ。
        DstAlpha = 0x304,
        /// 1 から面のアルファを引いたもの。
        OneMinusDstAlpha = 0x305,
        /// 面の色。
        DstColor = 0x306,
        /// 1 から面の色を引いたもの。
        OneMinusDstColor = 0x307,
        /// 描く色のアルファと、1 から面のアルファを引いたものの小さい方 (アルファには 1)。
        SrcAlphaSaturate = 0x308,
        /// 定数の色。
        ConstantColor = 0x8001,
        /// 1 から定数の色を引いたもの。
        OneMinusConstantColor = 0x8002,
        /// 定数の色のアルファ。
        ConstantAlpha = 0x8003,
        /// 1 から定数の色のアルファを引いたもの。
        OneMinusConstantAlpha = 0x8004,
    }
}

impl From<SourceFactor> for Weight {
    fn from(factor: SourceFactor) -> Weight {
        match factor {
            SourceFactor::Zero => Weight::Zero,
            SourceFactor::One => Weight::One,
            SourceFactor::SrcAlpha => Weight::SrcAlpha,
            SourceFactor::OneMinusSrcAlpha => Weight::OneMinusSrcAlpha,
            SourceFactor::DstAlpha => Weight::DstAlpha,
            SourceFactor::OneMinusDstAlpha => Weight::OneMinusDstAlpha,
            SourceFactor::DstColor => Weight::DstColor,
            SourceFactor::OneMinusDstColor => Weight::OneMinusDstColor,
            SourceFactor::SrcAlphaSaturate => Weight::SrcAlphaSaturate,
        }
    }
}

impl From<DestFactor> for Weight {
    fn from(factor: DestFactor) -> Weight {
        match factor {
            DestFactor::Zero => Weight::Zero,
            DestFactor::One => Weight::One,
            DestFactor::SrcColor => Weight::SrcColor,
            DestFactor::OneMinusSrcColor => Weight::OneMinusSrcColor,
            DestFactor::SrcAlpha => Weight::SrcAlpha,
            DestFactor::OneMinusSrcAlpha => Weight::OneMinusSrcAlpha,
            DestFactor::DstAlpha => Weight::DstAlpha,
            DestFactor::OneMinusDstAlpha => Weight::OneMinusDstAlpha,
        }
    }
}

/// glBlendFuncSeparate の四つの係数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Weights {
    /// 色の、描く側。
    #[save(1)]
    pub source: Weight,
    /// 色の、面の側。
    #[save(2)]
    pub dest: Weight,
    /// アルファの、描く側。
    #[save(3)]
    pub source_alpha: Weight,
    /// アルファの、面の側。
    #[save(4)]
    pub dest_alpha: Weight,
}

impl Weights {
    /// 語の四つ組の係数。
    ///
    /// # 契約
    /// - 拒む: どれかが係数の語でないか、面の側が GL_SRC_ALPHA_SATURATE なら `None`
    /// - 後: 色の描く側・面の側、アルファの描く側・面の側の順の係数 @test(sake-gl blending::tests::only_the_source_side_saturates)
    #[must_use]
    pub fn new(words: [u32; 4]) -> Option<Weights> {
        let [source, dest, source_alpha, dest_alpha] = words;
        let dest_side = |word| Weight::new(word).filter(|weight| *weight != Weight::SrcAlphaSaturate);
        Some(Weights { source: Weight::new(source)?, dest: dest_side(dest)?, source_alpha: Weight::new(source_alpha)?, dest_alpha: dest_side(dest_alpha)? })
    }
}

/// glBlendFunc の係数に足す、2.x の混ぜ方の状態。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Modern {
    /// glBlendFuncSeparate の係数。`None` は glBlendFunc の係数。
    #[save(1)]
    pub weights: Option<Weights>,
    /// 色の合わせ方。
    #[save(2)]
    pub color: Equation,
    /// アルファの合わせ方。
    #[save(3)]
    pub alpha: Equation,
    /// glBlendColor の色。
    #[save(4)]
    pub tint: [f32; 4],
}

impl Modern {
    /// 作ったときの値。
    pub const START: Modern = Modern { weights: None, color: Equation::Add, alpha: Equation::Add, tint: [0.0; 4] };

    /// 1.1 の混ぜ方では表せないか。
    ///
    /// # 契約
    /// - 後: 2.x の係数か、足す以外の合わせ方があれば真 @test(sake-gl blending::tests::anything_beyond_the_classic_state_is_extended)
    #[must_use]
    pub fn is_extended(&self) -> bool {
        self.weights.is_some() || self.color != Equation::Add || self.alpha != Equation::Add
    }

    /// 描く色 `source` を面の色 `held` に混ぜた色。どちらも 0 から 1 の赤・緑・青・アルファ。`classic` は glBlendFunc の係数。
    ///
    /// # 契約
    /// - 後: 仕様の式の値を 0 から 1 に止めたもの。小さい方と大きい方は係数を使わない @test(sake-gl blending::tests::results_stay_in_range)
    #[must_use]
    pub fn mixed(&self, (source_factor, dest_factor): (SourceFactor, DestFactor), source: [f32; 4], held: [f32; 4]) -> [f32; 4] {
        let classic = Weights { source: source_factor.into(), dest: dest_factor.into(), source_alpha: source_factor.into(), dest_alpha: dest_factor.into() };
        let weights = self.weights.absent(Absent::Omitted, classic);
        let ([_, _, _, source_alpha], [_, _, _, held_alpha], [_, _, _, tint_alpha]) = (source, held, self.tint);
        let one = |(drawn, kept, tint): (f32, f32, f32), (first, second): (Weight, Weight), equation: Equation, is_alpha: bool| {
            let factor = |weight: Weight| match weight {
                Weight::Zero => 0.0,
                Weight::One => 1.0,
                Weight::SrcColor => drawn,
                Weight::OneMinusSrcColor => 1.0 - drawn,
                Weight::SrcAlpha => source_alpha,
                Weight::OneMinusSrcAlpha => 1.0 - source_alpha,
                Weight::DstAlpha => held_alpha,
                Weight::OneMinusDstAlpha => 1.0 - held_alpha,
                Weight::DstColor => kept,
                Weight::OneMinusDstColor => 1.0 - kept,
                Weight::SrcAlphaSaturate if is_alpha => 1.0,
                Weight::SrcAlphaSaturate => source_alpha.min(1.0 - held_alpha),
                Weight::ConstantColor => tint,
                Weight::OneMinusConstantColor => 1.0 - tint,
                Weight::ConstantAlpha => tint_alpha,
                Weight::OneMinusConstantAlpha => 1.0 - tint_alpha,
            };
            let (near, far) = (drawn * factor(first), kept * factor(second));
            let joined = match equation {
                Equation::Add => near + far,
                Equation::Subtract => near - far,
                Equation::ReverseSubtract => far - near,
                Equation::Min => drawn.min(kept),
                Equation::Max => drawn.max(kept),
            };
            joined.clamp(0.0, 1.0)
        };
        let [red, green, blue, _] = [0, 1, 2, 3].map(|index| (part(source, index), part(held, index), part(self.tint, index)));
        let color = (weights.source, weights.dest);
        let alpha = (source_alpha, held_alpha, tint_alpha);
        [one(red, color, self.color, false), one(green, color, self.color, false), one(blue, color, self.color, false), one(alpha, (weights.source_alpha, weights.dest_alpha), self.alpha, true)]
    }
}

/// 色の `index` 番の成分 (4 つの外は 0)。
const fn part([red, green, blue, alpha]: [f32; 4], index: usize) -> f32 {
    match index {
        0 => red,
        1 => green,
        2 => blue,
        _ => alpha,
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Equation, Modern, Weight, Weights};
    use crate::names::{DestFactor, SourceFactor};

    #[test]
    fn the_first_state_is_the_classic_one() {
        assert!(!Modern::START.is_extended());
        assert!(Modern { color: Equation::Min, ..Modern::START }.is_extended());
        assert!(Modern { alpha: Equation::Max, ..Modern::START }.is_extended());
        assert!(Modern { weights: Weights::new([1, 0, 1, 0]), ..Modern::START }.is_extended());
    }

    #[test]
    fn only_the_source_side_saturates() {
        assert!(Weights::new([0x308, 0, 0x308, 0]).is_some());
        assert_eq!(Weights::new([1, 0x308, 1, 0]), None);
        assert_eq!(Weights::new([1, 0, 1, 0x308]), None);
        assert_eq!(Weights::new([0x1234, 0, 1, 0]), None);
    }

    fn weight() -> impl Strategy<Value = Weight> {
        proptest::sample::select(Weight::ALL)
    }

    proptest! {
        #[test]
        fn anything_beyond_the_classic_state_is_extended(separate in any::<bool>(), color in proptest::sample::select(Equation::ALL), alpha in proptest::sample::select(Equation::ALL)) {
            let weights = separate.then(|| Weights::new([1, 0, 1, 0])).flatten();
            let modern = Modern { weights, color, alpha, ..Modern::START };
            prop_assert_eq!(modern.is_extended(), separate || color != Equation::Add || alpha != Equation::Add);
        }

        #[test]
        fn results_stay_in_range(source in any::<[u8; 4]>(), held in any::<[u8; 4]>(), tint in any::<[u8; 4]>(), factors in (weight(), weight(), weight(), weight()), color in proptest::sample::select(Equation::ALL), alpha in proptest::sample::select(Equation::ALL)) {
            let unit = |bytes: [u8; 4]| bytes.map(|byte| f32::from(byte) / 255.0);
            let weights = Weights { source: factors.0, dest: factors.1, source_alpha: factors.2, dest_alpha: factors.3 };
            let modern = Modern { weights: Some(weights), color, alpha, tint: unit(tint) };
            let mixed = modern.mixed((SourceFactor::One, DestFactor::Zero), unit(source), unit(held));
            prop_assert!(mixed.iter().all(|value| (0.0..=1.0).contains(value)));
            // 足すと引くは、描く側と面の側を入れ替えた形。
            if color == Equation::Subtract {
                let turned = Modern { color: Equation::ReverseSubtract, ..modern }.mixed((SourceFactor::One, DestFactor::Zero), unit(source), unit(held));
                let [red, ..] = mixed;
                let [other, ..] = turned;
                prop_assert!(red == 0.0 || other == 0.0);
            }
        }
    }
}
