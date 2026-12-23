//! 並べるディザの模様と、ハーフトーンのパレットの段の選び方。
//!
//! 模様は 1 から始まる順位で、同じ順位の数は模様ごとに決まる。二重の渦の 8x8 は、順位 26 が無く 29 が四つある (Windows の表のとおり)。

use crate::palette::{Pixel, Predefined};

/// 並べるディザの模様。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    /// 4x4 の Bayer の並び。
    Bayer4,
    /// 8x8 の Bayer の並び。
    Bayer8,
    /// 16x16 の Bayer の並び。
    Bayer16,
    /// 4x4 の渦。
    Spiral4,
    /// 8x8 の渦。
    Spiral8,
    /// 4x4 の二重の渦。
    Dual4,
    /// 8x8 の二重の渦。
    Dual8,
}

/// 4x4 の渦の順位。
const SPIRAL4: [[u8; 4]; 4] = [[16, 5, 9, 13], [12, 1, 2, 6], [8, 4, 3, 10], [15, 11, 7, 14]];

/// 8x8 の渦の順位。
const SPIRAL8: [[u8; 8]; 8] = [
    [62, 58, 46, 34, 29, 41, 53, 61],
    [54, 50, 28, 21, 17, 25, 49, 57],
    [42, 38, 16, 5, 9, 13, 37, 45],
    [32, 20, 12, 1, 2, 6, 22, 33],
    [35, 24, 8, 4, 3, 10, 18, 30],
    [47, 39, 15, 11, 7, 14, 40, 44],
    [59, 51, 27, 19, 23, 26, 52, 56],
    [63, 55, 43, 31, 36, 48, 60, 64],
];

/// 4x4 の二重の渦の順位。
const DUAL4: [[u8; 4]; 4] = [[1, 2, 6, 7], [4, 3, 5, 8], [6, 7, 1, 2], [5, 8, 4, 3]];

/// 8x8 の二重の渦の順位。
const DUAL8: [[u8; 8]; 8] = [
    [16, 5, 9, 13, 20, 24, 28, 17],
    [12, 1, 2, 6, 27, 32, 29, 21],
    [8, 4, 3, 10, 23, 31, 30, 25],
    [15, 11, 7, 14, 19, 29, 22, 18],
    [20, 24, 28, 17, 16, 5, 9, 13],
    [27, 32, 29, 21, 12, 1, 2, 6],
    [23, 31, 30, 25, 8, 4, 3, 10],
    [19, 29, 22, 18, 15, 11, 7, 14],
];

/// 16 ビットに詰める前に足す値の並び。
const PACKED: [[u8; 4]; 4] = [[0, 4, 1, 5], [6, 2, 7, 3], [1, 5, 0, 4], [7, 3, 6, 2]];

/// 繰り返す表の、列 `x`・行 `y` の値。
///
/// # 契約
/// - 後: 列と行を表の幅で割った余りの所の値 @kani(patterns_rank_from_one)
///
/// 篩型で絞らない: 位置はどの値でも (繰り返す)
#[flux_rs::spec(fn(&[[u8; _]; _], u32, u32) -> u32)]
fn tiled<const N: usize>(table: &[[u8; N]; N], x: u32, y: u32) -> u32 {
    let at = |place: u32| {
        let [low, ..] = place.to_le_bytes();
        usize::from(low).checked_rem(N).unwrap_or(0)
    };
    table.get(at(y)).and_then(|row| row.get(at(x))).copied().map_or(1, u32::from)
}

/// Bayer の並びの、`bits` ビットずつの列と行の順位。
///
/// # 契約
/// - 前: `bits` は 4 まで
/// - 後: 1 から 4 の `bits` 乗まで。一枚の中では全て別の順位 @kani(patterns_rank_from_one) @test(patterns_hold_every_rank)
///
/// 篩型で絞らない: 位置はどの値でも (下のビットだけを使う)
#[flux_rs::spec(fn(u32, u32, u32) -> u32)]
fn bayer(bits: u32, x: u32, y: u32) -> u32 {
    let mut rank = 0_u32;
    for at in 0..bits {
        let (across, down) = (x.wrapping_shr(at) & 1, y.wrapping_shr(at) & 1);
        rank = rank << 2 | (across ^ down) << 1 | down;
    }
    rank.wrapping_add(1)
}

impl Pattern {
    /// 一枚の順位の数。
    ///
    /// # 契約
    /// - 後: 一番大きい順位 @kani(patterns_rank_from_one)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(crate) const fn ranks(self) -> u32 {
        match self {
            Pattern::Bayer4 | Pattern::Spiral4 => 16,
            Pattern::Bayer8 | Pattern::Spiral8 => 64,
            Pattern::Bayer16 => 256,
            Pattern::Dual4 => 8,
            Pattern::Dual8 => 32,
        }
    }

    /// 絵の列 `x`・行 `y` の順位。
    ///
    /// # 契約
    /// - 後: 1 から [`Pattern::ranks`] まで @kani(patterns_rank_from_one) @test(patterns_hold_every_rank)
    ///
    /// 篩型で絞らない: 位置はどの値でも (繰り返す)
    #[flux_rs::spec(fn(Self, u32, u32) -> u32)]
    pub(crate) fn rank(self, x: u32, y: u32) -> u32 {
        match self {
            Pattern::Bayer4 => bayer(2, x, y),
            Pattern::Bayer8 => bayer(3, x, y),
            Pattern::Bayer16 => bayer(4, x, y),
            Pattern::Spiral4 => tiled(&SPIRAL4, x, y),
            Pattern::Spiral8 => tiled(&SPIRAL8, x, y),
            Pattern::Dual4 => tiled(&DUAL4, x, y),
            Pattern::Dual8 => tiled(&DUAL8, x, y),
        }
    }
}

/// ハーフトーンのパレットの三原色の段の数 (赤・緑・青)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Cube {
    red: u32,
    green: u32,
    blue: u32,
}

/// 値 `value` を `levels` 段のどれにするか。`slope` は段の間の進みの倍率。
///
/// # 契約
/// - 前: 段は 2 から 8
/// - 後: 値を挟む二つの段のどちらか @kani(cube_levels_surround_the_value)
///
/// 篩型で絞らない: 段の数は [`Cube::of`] の値だけ
#[flux_rs::spec(fn(Pattern, u32, u32, u32, u8) -> u32)]
pub(super) fn chosen(pattern: Pattern, rank: u32, levels: u32, slope: u32, value: u8) -> u32 {
    let (value, steps) = (u32::from(value), levels.saturating_sub(1).max(1));
    let scaled = value.wrapping_mul(steps);
    let (low, high) = (scaled / 255, scaled.div_ceil(255));
    let start = high.saturating_sub(1).wrapping_mul(255).checked_div(steps).unwrap_or(0);
    let gone = value.wrapping_sub(start);
    let ranks = pattern.ranks();
    let up = if pattern == Pattern::Bayer16 {
        // 進みは 1 バイトで比べるので、段の終わりでは 0 に戻る。
        gone.wrapping_mul(slope) & 0xff > rank
    } else if levels == 2 {
        value.wrapping_mul(ranks.wrapping_add(1)) >= rank.wrapping_mul(255)
    } else {
        gone.wrapping_mul(steps).wrapping_mul(ranks) >= rank.wrapping_mul(256)
    };
    if up { high } else { low }
}

impl Cube {
    /// ハーフトーンのパレットの段。
    ///
    /// # 契約
    /// - 拒む: 白黒と灰色のパレットは `None`
    /// - 後: [`Predefined::cube`] の段の数 @kani(cube_indices_fit)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[flux_rs::spec(fn(Predefined) -> Option<Self>)]
    pub(crate) const fn of(kind: Predefined) -> Option<Cube> {
        let Some((red, green, blue)) = kind.cube() else { return None };
        Some(Cube { red, green, blue })
    }

    /// 絵の列 `x`・行 `y` の画素の番目。
    ///
    /// # 契約
    /// - 後: 三原色ごとに模様で選んだ段の、パレットの番目 @kani(cube_indices_fit) @test(patterns_follow_the_place)
    ///
    /// 篩型で絞らない: 位置と画素はどれでも
    #[flux_rs::spec(fn(Self, Pattern, u32, u32, [u8; _]) -> u8)]
    pub(crate) fn index(self, pattern: Pattern, x: u32, y: u32, [blue, green, red, _]: Pixel) -> u8 {
        let rank = pattern.rank(x, y);
        // 256 色のパレットだけ、赤と青の進みの倍率が入れ替わっている (16x16 だけに効く)。
        let swapped = self.red != self.blue;
        let slope = |own: u32, other: u32| if swapped { other } else { own }.saturating_sub(1);
        let red = chosen(pattern, rank, self.red, slope(self.red, self.blue), red);
        let green = chosen(pattern, rank, self.green, self.green.saturating_sub(1), green);
        let blue = chosen(pattern, rank, self.blue, slope(self.blue, self.red), blue);
        let [index, ..] = red.wrapping_mul(self.green).wrapping_add(green).wrapping_mul(self.blue).wrapping_add(blue).to_le_bytes();
        index
    }
}

/// 16 ビットに詰める前の、列 `x`・行 `y` の画素に模様を足す。`wide` は緑が 6 ビットか。
///
/// # 契約
/// - 後: 落とすビットの幅より小さい値を足して、255 に切り詰めた画素 @kani(packed_offsets_are_below_a_step)
///
/// 篩型で絞らない: 位置と画素はどれでも
#[flux_rs::spec(fn([u8; _], u32, u32, bool) -> [u8; _])]
pub(crate) fn packed_offset([blue, green, red, alpha]: Pixel, x: u32, y: u32, wide: bool) -> Pixel {
    let [offset, ..] = tiled(&PACKED, x, y).to_le_bytes();
    let half = if wide { offset >> 1 } else { offset };
    [blue.saturating_add(offset), green.saturating_add(half), red.saturating_add(offset), alpha]
}
