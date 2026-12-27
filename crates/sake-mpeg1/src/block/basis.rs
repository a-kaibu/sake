//! 逆 DCT の基底。

use sake_save::Save;
use super::*;

/// cos(kπ/16)/2 を 2^30 倍して丸めた値 (k = 1..=7)。
pub(super) const HALF_COSINE: [i64; 7] = [526_555_088, 496_004_047, 446_391_849, 379_625_062, 298_269_498, 205_451_603, 104_738_319];

/// 一つの係数の、左上の 4x4 の基底の絵。
pub(super) type Basis = [i16; 16];

/// 1 次元の基底の値 (2^30 倍)。
///
/// # 契約
/// - 後: 周波数 0 なら √(1/8)、ほかは cos((2x+1)uπ/16)/2 @test(cosines_cover_the_whole_block)
pub(super) const fn cosine(frequency: usize, at: usize) -> i64 {
    // √(1/8) = cos(π/4)/2。
    let angle = if frequency == 0 { 4 } else { at.wrapping_mul(2).wrapping_add(1).wrapping_mul(frequency) % 32 };
    let [c1, c2, c3, c4, c5, c6, c7] = HALF_COSINE;
    match angle {
        1 | 31 => c1,
        2 | 30 => c2,
        3 | 29 => c3,
        4 | 28 => c4,
        5 | 27 => c5,
        6 | 26 => c6,
        7 | 25 => c7,
        9 | 23 => c7.wrapping_neg(),
        10 | 22 => c6.wrapping_neg(),
        11 | 21 => c5.wrapping_neg(),
        12 | 20 => c4.wrapping_neg(),
        13 | 19 => c3.wrapping_neg(),
        14 | 18 => c2.wrapping_neg(),
        15 | 17 => c1.wrapping_neg(),
        // 奇数と 8 未満の周波数の積は、8 の倍数にならない。
        _ => 0,
    }
}

/// 周波数 (`vertical`, `horizontal`) の画素 (`row`, `column`) の基底: 2^17 倍を 0 へ 1/2 近づけて切り捨てた値。
///
/// # 契約
/// - 後: 絶対値が 2^15 未満の、Windows の復号器の基底 @test(the_bases_are_the_measured_ones)
pub(super) const fn basis(vertical: usize, horizontal: usize, row: usize, column: usize) -> i16 {
    // 2^60 倍の積から 2^17 倍へ 43 ビット落とす。
    let product = cosine(vertical, row).wrapping_mul(cosine(horizontal, column));
    let size = product.unsigned_abs().saturating_sub(1 << 42) >> 43;
    let [low, high, ..] = size.to_le_bytes();
    let size = i16::from_le_bytes([low, high]);
    if product.is_negative() { size.wrapping_neg() } else { size }
}

/// 係数の番目ごとの、足す組の番号と基底の絵。
#[derive(Clone, Debug, Save)]
#[save(transparent)]
pub(crate) struct Bases(pub(super) Vec<(Fold, Basis)>);

/// 基底の絵の折り返し方。偶数の周波数は対称、奇数は反対称。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Fold {
    #[save(1)]
    Even,
    #[save(2)]
    OddAcross,
    #[save(3)]
    OddDown,
    #[save(4)]
    OddBoth,
}

impl Bases {
    /// 全ての係数の基底の絵 (ジグザグの順)。
    ///
    /// # 契約
    /// - 後: 64 個の基底 @test(the_bases_are_the_measured_ones)
    pub(crate) fn new() -> Bases {
        Bases(
            ZIGZAG
                .iter()
                .map(|&place| {
                    let (vertical, horizontal) = (usize::from(place / 8), usize::from(place % 8));
                    let fold = match (vertical % 2, horizontal % 2) {
                        (0, 0) => Fold::Even,
                        (0, _) => Fold::OddAcross,
                        (_, 0) => Fold::OddDown,
                        (..) => Fold::OddBoth,
                    };
                    (fold, std::array::from_fn(|at| basis(vertical, horizontal, at / 4, at % 4)))
                })
                .collect(),
        )
    }
}
