//! 128 ビットの値の、値だけで決まる演算: 欄の幅・符号・半分の種類と、二項・単項の演算の値。


use sake_cpu::inst::sse::Lane;
use super::float::{Change, FloatBin, FloatUn};
use sake_cpu::ieee::Size;

mod meaning;
pub(super) use self::meaning::{build};

/// 128 ビットの値の 64 ビットの半分。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Half {
    /// 下位。
    Low,
    /// 上位。
    High,
}

listed! {
/// 8・16 ビットの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tiny {
    /// 8 ビット。
    B,
    /// 16 ビット。
    W,
}
}

listed! {
/// 8・16・32 ビットの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Short {
    /// 8 ビット。
    B,
    /// 16 ビット。
    W,
    /// 32 ビット。
    D,
}
}

listed! {
/// 16・32 ビットの欄 (半分の幅へ詰める元)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Middle {
    /// 16 ビット。
    W,
    /// 32 ビット。
    D,
}
}

impl Tiny {
    /// # 契約
    /// - 後: 同じ幅の欄 @test(vector_nodes_mean_what_the_lane_functions_compute)
    #[must_use]
    pub const fn lane(self) -> Lane {
        match self {
            Tiny::B => Lane::B,
            Tiny::W => Lane::W,
        }
    }

    /// # 契約
    /// - 後: 倍の幅の欄 @test(vector_nodes_mean_what_the_lane_functions_compute)
    #[must_use]
    pub(crate) const fn doubled(self) -> Lane {
        match self {
            Tiny::B => Lane::W,
            Tiny::W => Lane::D,
        }
    }
}

impl Short {
    /// # 契約
    /// - 後: 同じ幅の欄 @test(vector_nodes_mean_what_the_lane_functions_compute)
    #[must_use]
    pub const fn lane(self) -> Lane {
        match self {
            Short::B => Lane::B,
            Short::W => Lane::W,
            Short::D => Lane::D,
        }
    }

    /// # 契約
    /// - 後: 倍の幅の欄 @test(vector_nodes_mean_what_the_lane_functions_compute)
    #[must_use]
    pub(crate) const fn doubled(self) -> Lane {
        match self {
            Short::B => Lane::W,
            Short::W => Lane::D,
            Short::D => Lane::Q,
        }
    }
}

impl Middle {
    /// # 契約
    /// - 後: 同じ幅の欄 @test(vector_nodes_mean_what_the_lane_functions_compute)
    #[must_use]
    pub const fn lane(self) -> Lane {
        match self {
            Middle::W => Lane::W,
            Middle::D => Lane::D,
        }
    }

    /// # 契約
    /// - 後: 半分の幅の欄 @test(vector_nodes_mean_what_the_lane_functions_compute)
    #[must_use]
    pub(crate) const fn halved(self) -> Lane {
        match self {
            Middle::W => Lane::B,
            Middle::D => Lane::W,
        }
    }
}

/// 整数を符号つきと見るか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sign {
    /// 符号つき。
    Signed,
    /// 符号なし。
    Unsigned,
}

/// 二つの 128 ビットの値の演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VectorBin {
    /// ビットごとの積。
    And,
    /// `a & !b`。
    AndNot,
    /// ビットごとの和。
    Or,
    /// ビットごとの排他的和。
    Xor,
    /// 欄ごとの和 (桁あふれは捨てる)。
    Add(Lane),
    /// 欄ごとの差 (桁あふれは捨てる)。
    Sub(Lane),
    /// 16 ビットの欄ごとの積の下位。
    MulWord,
    /// 32 ビットの欄ごとの積の下位。
    MulDword,
    /// 64 ビットの欄ごとの積の下位。
    MulQword,
    /// 欄が等しければ全てのビットが 1、違えば 0。
    Equal(Lane),
    /// 符号つきで `a` の欄が大きければ全てのビットが 1、他は 0。
    Greater(Lane),
    /// 符号なしで `a` の欄が大きければ全てのビットが 1、他は 0。
    GreaterUnsigned(Short),
    /// 小さい方の欄。
    Min(Sign, Short),
    /// 大きい方の欄。
    Max(Sign, Short),
    /// 欄の範囲に切り詰める和。
    AddClamped(Sign, Tiny),
    /// 欄の範囲に切り詰める差。
    SubClamped(Sign, Tiny),
    /// 符号なしの平均 (`(a + b + 1) / 2`)。
    Average(Tiny),
    /// 半分の欄どうしの、倍の幅の積。
    MulLong(Sign, Half, Short),
    /// 符号つきの欄を、半分の幅の (符号つきか符号なしの) 範囲に切り詰めて詰める。`a` が下位、`b` が上位。
    Narrow(Sign, Middle),
    /// 符号つきの 16 ビットの欄の積を、隣どうしで足した 32 ビットの欄。
    MulAdd,
    /// `a` のバイトのうち、`b` のバイトの値の番号のもの (16 以上なら 0)。
    Swizzle,
    /// 浮動小数点の欄ごとの演算。
    Float(FloatBin, Size),
}

/// 一つの 128 ビットの値の演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VectorUn {
    /// ビットごとの否定。
    Not,
    /// 符号つきの絶対値 (最小値はそのまま)。
    Abs(Lane),
    /// 符号を反した値。
    Neg(Lane),
    /// バイトごとの、1 のビットの数。
    CountOnes,
    /// 半分の欄を倍の幅へ広げる。
    Extend(Sign, Half, Short),
    /// 隣どうしの欄を、倍の幅で足す。
    AddPairs(Sign, Tiny),
    /// 浮動小数点の欄ごとの演算。
    Float(FloatUn, Size),
    /// 欄の種類の変換。
    Change(Change),
}

/// 全ての幅の欄。
pub(super) const WIDTHS: [Lane; 4] = [Lane::B, Lane::W, Lane::D, Lane::Q];
