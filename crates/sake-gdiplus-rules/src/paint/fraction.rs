//! `GdipDrawImageRect` の描く先の指定の読み方。整数でない指定は、そのまま軸に沿った対応の始まりと長さにする
//! (guest/gdipfr.golden、変換の下は guest/gdipnf.golden)。

#[cfg(test)]
mod tests;

use sake_geom::Size;
use sake_vector::real::Real;

use crate::matrix::Matrix;
use crate::paint::sample::{Boxed, Laid, laid, moved, whole_rect};

/// 絵を描く先の指定。整数でない長方形には整数の長方形が無いので、取り違えて描けない。
#[derive(Clone, Copy, Debug)]
pub enum Aim {
    /// 整数の位置と大きさ。大きさが負なら、その向きに裏返す (guest/gdipng.golden)。
    Whole(Boxed),
    /// 整数でない位置か大きさ。指定した始まりと長さ (guest/gdipfr.golden)。大きさは正。
    Fraction([Laid; 2]),
}

impl Aim {
    /// `[x, y, 幅, 高さ]` の指定。整数でなく大きさが正でもなければ `None`。
    ///
    /// # 契約
    /// - 後: 整数なら `Whole`、整数でなければ大きさが正の時だけ `Fraction` @proptest(sake_gdiplus_rules::paint::fraction::tests::only_a_positive_fraction_is_a_target)
    #[must_use]
    pub fn of([x, y, width, height]: [Real; 4]) -> Option<Aim> {
        if let Some([x, y, width, height]) = whole_rect([x, y, width, height]) {
            return Some(Aim::Whole(Boxed { x, y, width, height }));
        }
        (Real::ZERO.below(width) && Real::ZERO.below(height)).then_some(Aim::Fraction([Laid { start: x, length: width }, Laid { start: y, length: height }]))
    }

    /// 整数の長方形。
    #[must_use]
    pub const fn boxed(self) -> Option<Boxed> {
        match self {
            Aim::Whole(boxed) => Some(boxed),
            Aim::Fraction(_) => None,
        }
    }

    /// 変換 `placing` の下で、軸に沿って置くときの横と縦。裏返しと回転は `None`。
    #[must_use]
    pub fn straight(self, placing: &Matrix) -> Option<[Laid; 2]> {
        match self {
            Aim::Whole(boxed) => laid(placing, boxed).filter(|_| boxed.width >= 0 && boxed.height >= 0),
            Aim::Fraction(laid) => moved(placing, laid),
        }
    }
}

/// 長さ `[幅, 高さ]` が、どちらも元の大きさの半分以上か。双線形でこれより小さく縮める形は記録と合わない。
///
/// # 契約
/// - 後: 半分より短い向きがあれば偽 @proptest(sake_gdiplus_rules::paint::fraction::tests::half_of_the_source_is_the_least)
#[must_use]
pub fn at_least_half([width, height]: [Real; 2], source: Size<u32>) -> bool {
    let enough = |length: Real, source: u32| !(length + length).below(Real::from_int(source.cast_signed()));
    enough(width, source.width) && enough(height, source.height)
}
