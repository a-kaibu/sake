//! JPEG の係数の区画を標本にする。
//!
//! 整数の逆変換は、Windows の並列命令と同じ所で 16 ビットに折り返し、同じ所で挟む。

use super::Block;

/// 13 ビットの固定小数点の、余弦から作る定数。
const HALF_SQRT2_COS6: i32 = 4433;
const COS2_LESS_COS6: i32 = 6270;
const COS2_AND_COS6: i32 = -15137;
const ROOT: i32 = 9633;
const WIDE: i32 = -16069;
const NARROW: i32 = -3196;
const OUTER: i32 = -7373;
const INNER: i32 = -20995;
/// 奇数番目の係数の、残りの重み (7, 5, 3, 1 番目)。
const REST: [i32; 4] = [2446, 16819, 25172, 12299];

/// 量子化の表 (行の順)。
pub(super) type Quants = [u16; 64];

/// 8 個の係数の一次元の逆変換。結果は 13 ビットの固定小数点のまま。
///
/// # 契約
/// - 後: 偶数番目の和と差、奇数番目の和と差から作る 8 個の値 @test(jpegs_match_the_reference)
///
/// 篩型で絞らない: 係数はどの値でも (16 ビットの和と 32 ビットの積で折り返す)
#[flux_rs::spec(fn([i16; 8]) -> [i32; 8])]
fn turn([c0, c1, c2, c3, c4, c5, c6, c7]: [i16; 8]) -> [i32; 8] {
    let times = |value: i16, by: i32| i32::from(value).wrapping_mul(by);
    let low = times(c2, HALF_SQRT2_COS6).wrapping_add(times(c6, HALF_SQRT2_COS6.wrapping_add(COS2_AND_COS6)));
    let high = times(c2, HALF_SQRT2_COS6.wrapping_add(COS2_LESS_COS6)).wrapping_add(times(c6, HALF_SQRT2_COS6));
    let sum = i32::from(c0.wrapping_add(c4)).wrapping_shl(13);
    let difference = i32::from(c0.wrapping_sub(c4)).wrapping_shl(13);
    let even = [sum.wrapping_add(high), difference.wrapping_add(low), difference.wrapping_sub(low), sum.wrapping_sub(high)];

    let (z3, z4) = (c7.wrapping_add(c3), c5.wrapping_add(c1));
    let third = times(z3, ROOT.wrapping_add(WIDE)).wrapping_add(times(z4, ROOT));
    let fourth = times(z3, ROOT).wrapping_add(times(z4, ROOT.wrapping_add(NARROW)));
    let [seven, five, three, one] = REST;
    let pair = |a: i16, by: i32, b: i16, shared: i32, more: i32| {
        times(a, by.wrapping_add(shared)).wrapping_add(times(b, shared)).wrapping_add(more)
    };
    let odd = [
        pair(c1, one, c7, OUTER, fourth),
        pair(c3, three, c5, INNER, third),
        pair(c5, five, c3, INNER, fourth),
        pair(c7, seven, c1, OUTER, third),
    ];
    let [e0, e1, e2, e3] = even;
    let [o0, o1, o2, o3] = odd;
    [
        e0.wrapping_add(o0),
        e1.wrapping_add(o1),
        e2.wrapping_add(o2),
        e3.wrapping_add(o3),
        e3.wrapping_sub(o3),
        e2.wrapping_sub(o2),
        e1.wrapping_sub(o1),
        e0.wrapping_sub(o0),
    ]
}

/// `value` を `bits` ビットだけ小さくし、四捨五入して 16 ビットに挟む。
///
/// # 契約
/// - 後: 16 ビットの範囲の値 @test(jpegs_match_the_reference)
///
/// 篩型で絞らない: 値はどれでも。`bits` は 1 から 31
#[flux_rs::spec(fn(i32, u32) -> i16)]
fn settle(value: i32, bits: u32) -> i16 {
    let rounded = value.wrapping_add(1_i32.wrapping_shl(bits.wrapping_sub(1))).wrapping_shr(bits);
    let [low, high, ..] = rounded.clamp(i32::from(i16::MIN), i32::from(i16::MAX)).to_le_bytes();
    i16::from_le_bytes([low, high])
}

/// 一辺が `side` の標本に縮めた一つの区画 (8 個おきの行の順)。
///
/// # 契約
/// - 後: 一辺が 8 なら [`full`]、4 と 2 と 1 なら低い係数だけから作る標本。余りは 128 @test(shrunk_jpegs_match_windows)
///
/// 篩型で絞らない: 係数はどの値でも
#[flux_rs::spec(fn(&Block, &Quants, usize) -> [u8; 64])]
pub(super) fn samples(block: &Block, quants: &Quants, side: usize) -> [u8; 64] {
    let (turned, near): (fn([i16; 8]) -> [i32; 8], u32) = match side {
        4 => (halved, 1),
        2 => (quartered, 2),
        1 => {
            // 直流だけ。
            let level = block.first().copied().unwrap_or(0).wrapping_mul(quants.first().copied().unwrap_or(0).cast_signed());
            return [sample(settle(i32::from(level), 3)); 64];
        }
        _ => return full(block, quants),
    };
    let whole = scaled(block, quants);
    let mut columns = [[0_i16; 8]; 8];
    for x in 0..8 {
        for (row, value) in columns.iter_mut().zip(turned(column(&whole, x))).take(side) {
            if let Some(to) = row.get_mut(x) {
                *to = settle(value, 11_u32.wrapping_add(near));
            }
        }
    }
    let mut out = [128_u8; 64];
    for (to, row) in out.as_chunks_mut::<8>().0.iter_mut().zip(columns).take(side) {
        for (to, value) in to.iter_mut().zip(turned(row)).take(side) {
            *to = sample(settle(value, 18_u32.wrapping_add(near)));
        }
    }
    out
}

/// 量子化の表を掛けた係数。
///
/// # 契約
/// - 後: 係数ごとの積の下の 16 ビット @test(jpegs_match_the_reference)
///
/// 篩型で絞らない: 係数はどの値でも
#[flux_rs::spec(fn(&Block, &Quants) -> [i16; 64])]
fn scaled(block: &Block, quants: &Quants) -> [i16; 64] {
    let mut whole = [0; 64];
    for ((to, &coefficient), &quant) in whole.iter_mut().zip(block).zip(quants) {
        *to = coefficient.wrapping_mul(quant.cast_signed());
    }
    whole
}

/// 8 行の `x` 列目。
///
/// # 契約
/// - 後: 上の行からの値。無い列は 0 @test(jpegs_match_the_reference)
///
/// 篩型で絞らない: 係数はどの値でも
#[flux_rs::spec(fn(&[i16; 64], usize) -> [i16; 8])]
fn column(whole: &[i16; 64], x: usize) -> [i16; 8] {
    let mut column = [0; 8];
    for (to, row) in column.iter_mut().zip(whole.as_chunks::<8>().0) {
        *to = row.get(x).copied().unwrap_or(0);
    }
    column
}

/// 128 を足して 8 ビットに挟んだ標本。
///
/// # 契約
/// - 後: 標本の範囲に収まる値 @test(jpegs_match_the_reference)
///
/// 篩型で絞らない: 値はどれでも
#[flux_rs::spec(fn(i16) -> u8)]
fn sample(value: i16) -> u8 {
    let [low, ..] = value.clamp(-128, 127).wrapping_add(128).to_le_bytes();
    low
}

/// 8 個の係数から 4 個の値を作る一次元の逆変換。5 個目の係数は使わない。結果は 14 ビットの固定小数点のまま。
///
/// # 契約
/// - 後: 初めの 4 個の値。余りは 0 @test(shrunk_jpegs_match_windows)
///
/// 篩型で絞らない: 係数はどの値でも (折り返す)
#[flux_rs::spec(fn([i16; 8]) -> [i32; 8])]
fn halved([c0, c1, c2, c3, _, c5, c6, c7]: [i16; 8]) -> [i32; 8] {
    let sum = i32::from(c0).wrapping_shl(14);
    let even = weighed([(c2, 15137), (c6, -6270), (0, 0), (0, 0)]);
    let inner = weighed([(c7, -1730), (c5, 11893), (c3, -17799), (c1, 8697)]);
    let outer = weighed([(c7, -4176), (c5, -4926), (c3, 7373), (c1, 20995)]);
    let (top, middle) = (sum.wrapping_add(even), sum.wrapping_sub(even));
    [top.wrapping_add(outer), middle.wrapping_add(inner), middle.wrapping_sub(inner), top.wrapping_sub(outer), 0, 0, 0, 0]
}

/// 8 個の係数から 2 個の値を作る一次元の逆変換。直流と奇数番目の係数だけを使う。結果は 15 ビットの固定小数点のまま。
///
/// # 契約
/// - 後: 初めの 2 個の値。余りは 0 @test(shrunk_jpegs_match_windows)
///
/// 篩型で絞らない: 係数はどの値でも (折り返す)
#[flux_rs::spec(fn([i16; 8]) -> [i32; 8])]
fn quartered([c0, c1, _, c3, _, c5, _, c7]: [i16; 8]) -> [i32; 8] {
    let sum = i32::from(c0).wrapping_shl(15);
    let odd = weighed([(c7, -5906), (c5, 6967), (c3, -10426), (c1, 29692)]);
    [sum.wrapping_add(odd), sum.wrapping_sub(odd), 0, 0, 0, 0, 0, 0]
}

/// 係数と重みの積の和。
///
/// # 契約
/// - 後: 32 ビットで折り返した和 @test(shrunk_jpegs_match_windows)
///
/// 篩型で絞らない: 係数はどの値でも (折り返す)
#[flux_rs::spec(fn([(i16, i32); 4]) -> i32)]
fn weighed(parts: [(i16, i32); 4]) -> i32 {
    parts.into_iter().fold(0_i32, |sum, (value, by)| sum.wrapping_add(i32::from(value).wrapping_mul(by)))
}

/// 元の大きさの一つの区画の標本 (行の順)。
///
/// # 契約
/// - 後: 量子化を戻し、縦、横の順に逆変換して 128 を足し、8 ビットに挟んだ標本 @test(jpegs_match_the_reference)
///
/// 篩型で絞らない: 係数はどの値でも
#[flux_rs::spec(fn(&Block, &Quants) -> [u8; 64])]
fn full(block: &Block, quants: &Quants) -> [u8; 64] {
    let whole = scaled(block, quants);
    let flat = block.iter().skip(8).all(|&coefficient| coefficient == 0);
    let mut columns = [[0_i16; 8]; 8];
    let first = whole.as_chunks::<8>().0.first().copied().unwrap_or([0; 8]);
    if flat {
        // 縦に変わらないときだけは、挟まずに折り返す。
        columns = [first.map(|value| value.wrapping_shl(2)); 8];
    } else {
        for x in 0..8 {
            for (row, value) in columns.iter_mut().zip(turn(column(&whole, x))) {
                if let Some(to) = row.get_mut(x) {
                    *to = settle(value, 11);
                }
            }
        }
    }
    let mut out = [0_u8; 64];
    for (to, row) in out.as_chunks_mut::<8>().0.iter_mut().zip(columns) {
        *to = turn(row).map(|value| sample(settle(value, 18)));
    }
    out
}

/// 隣の区画の直流から見込む係数: 行の順の位置と、周りの 5x5 の直流の重み。
type Estimate = (usize, [i64; 25]);

/// 交流がまだ何も届いていないときの見込み。
const UNSEEN: [Estimate; 10] = [
    (1, [-1, -1, 0, 1, 1, -3, 13, 0, -13, 3, -3, 38, 0, -38, 3, -3, 13, 0, -13, 3, -1, -1, 0, 1, 1]),
    (8, [-1, -3, -3, -3, -1, -1, 13, 38, 13, -1, 0, 0, 0, 0, 0, 1, -13, -38, -13, 1, 1, 3, 3, 3, 1]),
    (16, [0, 0, 1, 0, 0, 0, 2, 7, 2, 0, 0, -5, -14, -5, 0, 0, 2, 7, 2, 0, 0, 0, 1, 0, 0]),
    (9, [-1, 0, 0, 0, 1, 0, 9, 0, -9, 0, 0, 0, 0, 0, 0, 0, -9, 0, 9, 0, 1, 0, 0, 0, -1]),
    (2, [0, 0, 0, 0, 0, 0, 2, -5, 2, 0, 1, 7, -14, 7, 1, 0, 2, -5, 2, 0, 0, 0, 0, 0, 0]),
    (3, [0, 0, 0, 0, 0, 0, 1, 0, -1, 0, 0, 2, 0, -2, 0, 0, 1, 0, -1, 0, 0, 0, 0, 0, 0]),
    (10, [0, 0, 0, 0, 0, 0, 1, -3, 1, 0, 0, 0, 0, 0, 0, 0, -1, 3, -1, 0, 0, 0, 0, 0, 0]),
    (17, [0, 0, 0, 0, 0, 0, 1, 0, -1, 0, 0, -3, 0, 3, 0, 0, 1, 0, -1, 0, 0, 0, 0, 0, 0]),
    (24, [0, 0, 0, 0, 0, 0, 1, 2, 1, 0, 0, 0, 0, 0, 0, 0, -1, -2, -1, 0, 0, 0, 0, 0, 0]),
    (0, [-2, -6, -8, -6, -2, -6, 6, 42, 6, -6, -8, 42, 152, 42, -8, -6, 6, 42, 6, -6, -2, -6, -8, -6, -2]),
];

/// 交流の一部が届いているときの見込み。
const SEEN: [Estimate; 5] = [
    (1, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -7, 50, 0, -50, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
    (8, [0, 0, -7, 0, 0, 0, 0, 50, 0, 0, 0, 0, 0, 0, 0, 0, 0, -50, 0, 0, 0, 0, 7, 0, 0]),
    (16, [0, 0, -1, 0, 0, 0, 0, 13, 0, 0, 0, 0, -24, 0, 0, 0, 0, 13, 0, 0, 0, 0, -1, 0, 0]),
    (9, [0, -1, 0, 1, 0, -1, 10, 0, -10, 1, 0, 0, 0, 0, 0, 1, -10, 0, 10, -1, 0, 1, 0, -1, 0]),
    (2, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -1, 13, -24, 13, -1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
];

/// 届いていない係数を、周りの直流から見込む。
///
/// `known` は、ジグザグの順の初めの 10 個の係数の届いていないビットの数 (何も届いていなければ `None`)。
///
/// # 契約
/// - 後: 0 で、まだ正確でない係数だけが見込みになる。何も届いていなければ、直流も周りとならす @test(jpegs_match_the_reference)
/// - 変える: block
///
/// 篩型で絞らない: 直流はどの値でも
#[flux_rs::spec(fn(&mut Block, &[i16; 25], &Quants, &[Option<u32>; 10]))]
pub(super) fn smooth(block: &mut Block, levels: &[i16; 25], quants: &Quants, known: &[Option<u32>; 10]) {
    let unseen = known.iter().skip(1).all(Option::is_none);
    let estimates: &[Estimate] = if unseen { &UNSEEN } else { &SEEN };
    let of = |at: usize| quants.get(at).copied().map_or(1, i64::from);
    for ((at, weights), left) in estimates.iter().zip(known.iter().cycle().skip(1)) {
        let Some(coefficient) = block.get_mut(*at) else { continue };
        if *at != 0 && (*coefficient != 0 || *left == Some(0)) {
            continue;
        }
        let sum = weights.iter().zip(levels).map(|(&weight, &level)| weight.wrapping_mul(i64::from(level))).fold(0_i64, i64::wrapping_add);
        let whole = sum.wrapping_mul(of(0));
        let quant = of(*at);
        let size = whole.wrapping_abs().wrapping_add(quant.wrapping_shl(7)).checked_div(quant.wrapping_shl(8)).unwrap_or(0);
        let size = match left {
            Some(bits) if *at != 0 => size.min(1_i64.wrapping_shl(*bits).wrapping_sub(1)),
            Some(_) | None => size,
        };
        let [low, high, ..] = if whole < 0 { size.wrapping_neg() } else { size }.to_le_bytes();
        *coefficient = i16::from_le_bytes([low, high]);
    }
}
