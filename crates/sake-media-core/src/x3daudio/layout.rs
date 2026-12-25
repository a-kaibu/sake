//! 話者の配置と、音の来る方を挟む二つの話者。

use core::cmp::Ordering;

use sake_float::{Floats, Raised, Single};

/// π。
pub const PI: u32 = 0x4049_0FDB;
/// 2π。方位がこの値のチャンネルは低音 (LFE)。
pub const TURN: u32 = 0x40C9_0FDB;
/// π/2。
pub const QUARTER: u32 = 0x3FC9_0FDB;
/// FLT_EPSILON。これ以下の長さと角は 0 とみなす。
pub const EPSILON: u32 = 0x3400_0000;

/// π/8、π/4、3π/4 と、それぞれの反対側。
const E8: u32 = 0x3EC9_0FDB;
const W8: u32 = 0xBEC9_0FDB;
const E4: u32 = 0x3F49_0FDB;
const W4: u32 = 0xBF49_0FDB;
const E34: u32 = 0x4016_CBE4;
const W34: u32 = 0xC016_CBE4;
const W2: u32 = 0xBFC9_0FDB;

/// 話者の配置 (SPEAKER_* の組) `mask` の話者の方位。低音の話者は入らず、`centerless` なら正面の中央も入らない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speakers {
    /// 正面の中央だけ。音は振り分けずに一つ目の欄へ足す。
    Center,
    /// 方位の並び。知らない配置では空。
    Around(&'static [u32]),
}

/// 配置 `mask` の話者。
///
/// # 契約
/// - 後: 知っている配置は、チャンネルの順の方位。知らない配置は空の並び @kani(x3d_speakers) @test(sake::guests x3dplace::the_default_host_matches_windows)
///
/// 篩型で絞らない: 配置はどの値でも (知らない配置は空の並び)
#[must_use]
pub const fn speakers(mask: u32, centerless: bool) -> Speakers {
    Speakers::Around(match (mask, centerless) {
        (0x4, _) => return Speakers::Center,
        (0x3 | 0xB, _) => &[W2, QUARTER],
        (0x33 | 0x3B, _) | (0x3F, true) => &[W4, E4, W34, E34],
        (0x3F, false) => &[W4, E4, 0, W34, E34],
        (0x60F, true) => &[W4, E4, W2, QUARTER],
        (0x60F, false) => &[W4, E4, 0, W2, QUARTER],
        (0x107, true) => &[W4, E4, PI],
        (0x107, false) => &[W4, E4, 0, PI],
        (0xFF, true) => &[W4, E4, W34, E34, W8, E8],
        (0xFF, false) => &[W4, E4, 0, W34, E34, W8, E8],
        (0x63F, true) => &[W4, E4, W34, E34, W2, QUARTER],
        (0x63F, false) => &[W4, E4, 0, W34, E34, W2, QUARTER],
        _ => &[],
    })
}

/// 音の来る方の両側の話者。
#[derive(Clone, Copy, Debug)]
pub struct Sides {
    /// 左の話者の欄の番号と、そこまでの角。
    pub left: (u32, Single),
    /// 右の話者の欄の番号と、そこまでの角。
    pub right: (u32, Single),
}

/// 話者の番号 `index` を、中央 (`centerless` のとき) と低音 (`mask` に在れば) の欄を飛ばした行列の行にする。
///
/// # 契約
/// - 後: `centerless` なら 1 より大きい番号を一つ、低音の欄があれば中央の話者の在る配置で 2、無い配置で 1 より大きい番号を一つずらした行 @kani(x3d_rows) @test(sake::guests x3dplace::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (話者は 7 つまでなので飽和しない)
#[must_use]
pub const fn row(index: u32, mask: u32, centerless: bool, lfe: bool) -> u32 {
    let row = if centerless && index > 1 { index.saturating_add(1) } else { index };
    let before = if mask & 0x4 != 0 { 2 } else { 1 };
    if lfe && row > before { row.saturating_add(1) } else { row }
}

/// 話者 `around` のうち、方位 `azimuth` の両側の番号と、そこまでの角と、比べるまでに起きた旗。
///
/// 片側が見つからなければ、両側とも一つ目の話者にする。
///
/// # 契約
/// - 後: 左は方位を越えない側で最も近い話者、右は反対側で最も近い話者。角は 0 以上 @test(sake::guests x3dplace::the_default_host_matches_windows)
///
/// 篩型で絞らない: 方位はどの値でも (NaN なら両側とも一つ目の話者)
#[must_use]
pub fn sides(floats: Floats, around: &[u32], azimuth: Single) -> (Sides, Raised) {
    let mut seen = Raised::default();
    let mut above = |one: Single, other: Single| {
        let (order, raised) = one.order(other);
        seen = seen.with(raised);
        order
    };
    let (zero, half, turn) = (floats.zero(), floats.single(PI), floats.single(TURN));
    let four = floats.single(0x4080_0000);
    let (mut left, mut right) = ((None, -four), (None, four));
    for (index, speaker) in (0u32..).zip(around) {
        let mut apart = azimuth - floats.single(*speaker);
        if above(apart, half) == Some(Ordering::Greater) {
            apart = apart - turn;
        } else if above(-half, apart) == Some(Ordering::Greater) {
            apart = apart + turn;
        }
        let side = above(zero, apart);
        let behind = matches!(side, Some(Ordering::Greater | Ordering::Equal));
        if behind && above(apart, left.1) == Some(Ordering::Greater) {
            left = (Some(index), apart);
        } else if matches!(side, Some(Ordering::Less | Ordering::Equal)) && above(right.1, apart) == Some(Ordering::Greater) {
            right = (Some(index), apart);
        }
    }
    let mut size = |value: Single| value.negated_if(above(zero, value) == Some(Ordering::Greater));
    let (to_left, to_right) = (size(left.1), size(right.1));
    let (from, to) = left.0.zip(right.0).unwrap_or((0, 0));
    (Sides { left: (from, to_left), right: (to, to_right) }, seen)
}

/// 行列の行 `row` が均して鳴らす行か。`lfe` は低音の行 (無ければ 0xFFFFFFFF)、`centerless` は正面の中央の話者を使わないこと。
///
/// # 契約
/// - 後: 低音の行と、中央を使わないときの 2 行目でなければ真 @kani(x3d_spread_rows)
///
/// 篩型で絞らない: 行はどの値でも (比べるだけ)
#[must_use]
pub const fn spreads(lfe: u32, centerless: bool, row: u32) -> bool {
    row != lfe && !(row == 2 && centerless)
}

/// `rows` 行の行列の、均して鳴らす行の数。
///
/// # 契約
/// - 後: 行の数から、低音の行と使わない中央の行を除いた数 (32 ビットで回る) @kani(x3d_spread_rows)
///
/// 篩型で絞らない: 行の数はどの値でも (実機と同じく 32 ビットで回る)
#[must_use]
pub const fn spread_rows(rows: u32, lfe: u32, centerless: bool) -> u32 {
    let rows = if lfe == u32::MAX { rows } else { rows.wrapping_sub(1) };
    if centerless { rows.wrapping_sub(1) } else { rows }
}

/// SPEAKER_LOW_FREQUENCY。
const LOW_FREQUENCY: u32 = 0x8;

/// 配置 `mask` の、低音の話者の欄の番号 (無ければ 0xFFFFFFFF)。
///
/// # 契約
/// - 後: 低音の話者があれば、それより前の (左前・右前・中央の) 話者の数 @kani(x3d_low_channel) @test(sake::guests x3dplace::the_default_host_matches_windows)
///
/// 篩型で絞らない: 配置はどの値でも (ビットを数えるだけ)
#[must_use]
pub const fn low_channel(mask: u32) -> u32 {
    if mask & LOW_FREQUENCY == 0 { u32::MAX } else { (mask & (LOW_FREQUENCY - 1)).count_ones() }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
