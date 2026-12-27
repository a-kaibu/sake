//! 段の演算 (D3DTEXTUREOP): 番号、引数の使い方、値の作り方。

use super::*;

/// 演算 (D3DTEXTUREOP)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Operation {
    /// 段を使わない。
    Disable,
    /// 一つ目の引数。`ahead` なら次の段のテクスチャを掛ける (PREMODULATE)。
    First {
        /// PREMODULATE か。
        ahead: bool,
    },
    /// 二つ目の引数。
    Second,
    /// 積の (2 の冪の) 倍。
    Product(Gain),
    /// 和。
    Sum,
    /// 和から半分を引いた値の倍。
    SignedSum(Gain),
    /// 差。
    Difference,
    /// 和から積を引いた値。
    SmoothSum,
    /// アルファの割合の混ぜ。
    Mix(Share),
    /// 掛けてあるテクスチャの、アルファの割合の混ぜ。
    MixPremultiplied,
    /// 色だけの演算: アルファと色を組にする。
    Pair(Pair),
    /// 凹凸。`bright` なら明るさも読む。
    Bump {
        /// BUMPENVMAPLUMINANCE か。
        bright: bool,
    },
    /// 色の内積を全ての段へ。
    Dot,
    /// 零番目の引数と、積の和。
    MultiplyAdd,
    /// 零番目の引数の割合の混ぜ。
    Lerp,
    /// 列挙に無い番号。
    Unlisted {
        /// 初めの段のアルファが 1 になる番号 (32) か。
        opaque: bool,
    },
}

/// 演算の倍率。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Gain {
    /// 1 倍。
    One,
    /// 2 倍。
    Two,
    /// 4 倍。
    Four,
}

/// 混ぜる割合のアルファ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Share {
    /// 頂点の色。
    Diffuse,
    /// テクスチャ。
    Texture,
    /// D3DRS_TEXTUREFACTOR。
    Factor,
    /// CURRENT。
    Current,
}

/// 段の答えの、引数を使う部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    /// 赤・緑・青。
    Color,
    /// アルファ。
    Alpha,
}

/// アルファと色の組の演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pair {
    /// MODULATEALPHA_ADDCOLOR。
    AlphaAddColor,
    /// MODULATECOLOR_ADDALPHA。
    ColorAddAlpha,
    /// MODULATEINVALPHA_ADDCOLOR。
    InverseAlphaAddColor,
    /// MODULATEINVCOLOR_ADDALPHA。
    InverseColorAddAlpha,
}

impl Operation {
    /// 番号 `code` の演算。
    ///
    /// # 契約
    /// - 後: 番号の演算 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) const fn of(code: u32) -> Self {
        match code {
            1 => Operation::Disable,
            2 => Operation::First { ahead: false },
            3 => Operation::Second,
            4 => Operation::Product(Gain::One),
            5 => Operation::Product(Gain::Two),
            6 => Operation::Product(Gain::Four),
            7 => Operation::Sum,
            8 => Operation::SignedSum(Gain::One),
            9 => Operation::SignedSum(Gain::Two),
            10 => Operation::Difference,
            11 => Operation::SmoothSum,
            12 => Operation::Mix(Share::Diffuse),
            13 => Operation::Mix(Share::Texture),
            14 => Operation::Mix(Share::Factor),
            15 => Operation::MixPremultiplied,
            16 => Operation::Mix(Share::Current),
            17 => Operation::First { ahead: true },
            18 => Operation::Pair(Pair::AlphaAddColor),
            19 => Operation::Pair(Pair::ColorAddAlpha),
            20 => Operation::Pair(Pair::InverseAlphaAddColor),
            21 => Operation::Pair(Pair::InverseColorAddAlpha),
            22 => Operation::Bump { bright: false },
            23 => Operation::Bump { bright: true },
            24 => Operation::Dot,
            25 => Operation::MultiplyAdd,
            26 => Operation::Lerp,
            other => Operation::Unlisted { opaque: other == 32 },
        }
    }

    /// 零番目・一つ目・二つ目の引数を読むか。
    ///
    /// # 契約
    /// - 後: 演算の式に出る引数が真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) const fn reads(self) -> [bool; 3] {
        match self {
            Operation::First { .. } => [false, true, false],
            Operation::Second => [false, false, true],
            Operation::MultiplyAdd | Operation::Lerp => [true, true, true],
            Operation::Disable | Operation::Product(_) | Operation::Sum | Operation::SignedSum(_) | Operation::Difference | Operation::SmoothSum | Operation::Mix(_) | Operation::MixPremultiplied | Operation::Pair(_) | Operation::Bump { .. } | Operation::Dot | Operation::Unlisted { .. } => [false, true, true],
        }
    }

    /// 引数に依らず、テクスチャのアルファを読むか。
    ///
    /// # 契約
    /// - 後: BLENDTEXTUREALPHA と BLENDTEXTUREALPHAPM なら真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) const fn mixes_texture(self) -> bool {
        matches!(self, Operation::Mix(Share::Texture) | Operation::MixPremultiplied)
    }
}

impl Operation {
    /// 引数 (零番目・一つ目・二つ目) の値。
    ///
    /// # 契約
    /// - 拒む: 組・凹凸・内積・列挙に無い番号と、使わない段の演算なら `None`
    /// - 後: 演算の式の、止める前の単精度の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn value(self, [zero, one, two]: [f32; 3], registers: &Registers) -> Option<f32> {
        let mix = |share: f32| two + share * (one - two);
        Some(match self {
            Operation::First { .. } => one,
            Operation::Second => two,
            Operation::Product(gain) => one * two * gain.factor(),
            Operation::Sum => one + two,
            Operation::SignedSum(gain) => (one + two - 0.5) * gain.factor(),
            Operation::Difference => one - two,
            Operation::SmoothSum => one + two - one * two,
            Operation::Mix(share) => mix(registers.share(share)),
            Operation::MixPremultiplied => one + two * (1.0 - registers.share(Share::Texture)),
            Operation::MultiplyAdd => zero + one * two,
            Operation::Lerp => zero * one + (1.0 - zero) * two,
            Operation::Disable | Operation::Pair(_) | Operation::Bump { .. } | Operation::Dot | Operation::Unlisted { .. } => return None,
        })
    }
}

impl Pair {
    /// 引数 `one`・`two` と、一つ目の引数のアルファ `alpha` の値。
    ///
    /// # 契約
    /// - 後: 演算の式の単精度の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn value(self, [_, one, two]: [f32; 3], alpha: f32) -> f32 {
        match self {
            Pair::AlphaAddColor => one + alpha * two,
            Pair::ColorAddAlpha => one * two + alpha,
            Pair::InverseAlphaAddColor => (1.0 - alpha) * two + one,
            Pair::InverseColorAddAlpha => (1.0 - one) * two + alpha,
        }
    }
}

impl Gain {
    /// 倍率。
    ///
    /// # 契約
    /// - 後: 1・2・4 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) const fn factor(self) -> f32 {
        match self {
            Gain::One => 1.0,
            Gain::Two => 2.0,
            Gain::Four => 4.0,
        }
    }
}
