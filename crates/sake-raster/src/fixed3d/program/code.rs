//! 画素シェーダーの命令の型。

use super::*;

/// 読むレジスター。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Register {
    /// r#。
    Temp(usize),
    /// v# (0 は頂点の色、1 は反射の色)。
    Color(usize),
    /// c#。
    Constant(usize),
    /// t# (ps_1_1 から ps_1_3)。
    Texture(usize),
}

impl Register {
    /// 書けるレジスターの値を、r# の並び `temps` か t# の並び `textures` から引く。
    ///
    /// # 契約
    /// - 後: r# か t# の番号の所。v# と c# と範囲の外は無い @test(sake_raster::fixed3d::program::tests::only_temporaries_and_textures_have_a_slot)
    pub fn slot<'a, T>(self, temps: &'a mut [T], textures: &'a mut [T]) -> Option<&'a mut T> {
        match self {
            Register::Temp(index) => temps.get_mut(index),
            Register::Texture(index) => textures.get_mut(index),
            Register::Color(_) | Register::Constant(_) => None,
        }
    }
}

/// 読んだ値に掛ける修飾。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modifier {
    /// そのまま。
    Plain,
    /// -x。
    Negate,
    /// x - 0.5。
    Bias,
    /// 0.5 - x。
    NegateBias,
    /// 2x - 1。
    Signed,
    /// 1 - 2x。
    NegateSigned,
    /// 1 - x。
    Complement,
    /// 2x。
    Twice,
    /// -2x。
    NegateTwice,
}

impl Modifier {
    pub(super) fn apply(self, value: f32) -> f32 {
        match self {
            Modifier::Plain => value,
            Modifier::Negate => -value,
            Modifier::Bias => value - 0.5,
            Modifier::NegateBias => 0.5 - value,
            Modifier::Signed => 2.0 * value - 1.0,
            Modifier::NegateSigned => 1.0 - 2.0 * value,
            Modifier::Complement => 1.0 - value,
            Modifier::Twice => 2.0 * value,
            Modifier::NegateTwice => -2.0 * value,
        }
    }
}

/// 読む引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Operand {
    /// レジスター。
    pub register: Register,
    /// 全ての成分に広げる一つの成分。
    pub replicate: Option<usize>,
    /// 修飾。
    pub modifier: Modifier,
}

/// 演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    /// a。
    Move(Operand),
    /// a + b。
    Add(Operand, Operand),
    /// a - b。
    Subtract(Operand, Operand),
    /// a b + c。
    MultiplyAdd(Operand, Operand, Operand),
    /// a b。
    Multiply(Operand, Operand),
    /// 三成分の内積。
    Dot3(Operand, Operand),
    /// 四成分の内積。
    Dot4(Operand, Operand),
    /// a b + (1 - a) c。
    Interpolate(Operand, Operand, Operand),
    /// a > 0.5 なら b、他は c。
    Above(Operand, Operand, Operand),
    /// a >= 0 なら b、他は c。
    Positive(Operand, Operand, Operand),
    /// bem: a の赤と緑に、書く r# の番号の段の凹凸の行列を掛けた b の赤と緑を足す。
    Bump(Operand, Operand),
}

/// 答えに掛ける倍率。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    /// x1。
    One,
    /// _x2。
    Twice,
    /// _x4。
    Four,
    /// _x8。
    Eight,
    /// _d2。
    Half,
    /// _d4。
    Quarter,
    /// _d8。
    Eighth,
}

impl Scale {
    pub(super) const fn factor(self) -> f32 {
        match self {
            Scale::One => 1.0,
            Scale::Twice => 2.0,
            Scale::Four => 4.0,
            Scale::Eight => 8.0,
            Scale::Half => 0.5,
            Scale::Quarter => 0.25,
            Scale::Eighth => 0.125,
        }
    }
}

/// 一つの命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    /// 演算。
    pub operation: Operation,
    /// 書く r# か t#。
    pub to: Register,
    /// 書く成分 (下の桁から赤、緑、青、アルファ)。
    pub mask: u8,
    /// _sat。
    pub saturate: bool,
    /// 倍率。
    pub scale: Scale,
}

/// 同じ枠で実行する命令。どちらも書く前の値を読む。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Issue {
    /// 一つ目。
    pub first: Step,
    /// 並べて実行する二つ目。
    pub second: Option<Step>,
}

/// ps_1_4 の texld と texcrd の座標の元。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TexOrigin {
    /// t# (番号の組の座標)。
    Set(usize),
    /// r# (段の前で書いた値)。
    Temp(usize),
}

/// ps_1_4 の texld と texcrd の座標の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TexSource {
    /// 元。
    pub from: TexOrigin,
    /// 三つ目の成分に四つ目を読むか (.xyw)。
    pub fourth: bool,
    /// 横と縦を三つ目の成分で割るか (_dz と _dw)。
    pub divide: bool,
}

/// テクスチャの命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fetch {
    /// tex・texld: 段の番号のテクスチャを、段の座標で読む。
    Sample {
        /// 書くレジスター。
        to: Register,
        /// 段と座標の番号。
        stage: usize,
    },
    /// texcoord: 段の座標を 0 から 1 で止め、アルファを 1 にする。
    Coordinate {
        /// 書くレジスター。
        to: Register,
        /// 座標の番号。
        stage: usize,
    },
    /// ps_1_4 の texld: 段の番号のテクスチャを、引数の座標で読む。
    Load {
        /// 書く r#。
        to: Register,
        /// 段の番号。
        stage: usize,
        /// 座標の引数。
        source: TexSource,
    },
    /// texcrd: 引数の座標を置く。割るなら赤と緑、他は赤緑青。
    Copy {
        /// 書く r#。
        to: Register,
        /// 座標の引数。
        source: TexSource,
    },
    /// 先に読んだレジスターの値で、次を読むか計算する命令。
    Dependent {
        /// 書くレジスター。
        to: Register,
        /// 段と座標の番号。
        stage: usize,
        /// 読む前の値。
        source: Operand,
        /// 値の使い方。
        lookup: Lookup,
    },
    /// texkill: 段の座標に負の成分があれば画素を捨てる。
    Kill {
        /// 座標の番号。
        stage: usize,
    },
    /// ps_1_4 の texkill の r#: 赤緑青に負の成分があれば画素を捨てる。
    KillTemp(usize),
    /// texm3x2depth: 前の段と段の座標と `source` の内積の比を画素の奥行にする。
    DepthRows {
        /// 段と座標の番号。
        stage: usize,
        /// 読む前の値。
        source: Operand,
    },
    /// ps_1_4 の texdepth: r# の赤を緑で割った値を画素の奥行にする。
    DepthRatio(usize),
}
