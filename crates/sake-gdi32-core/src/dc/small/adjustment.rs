//! `COLORADJUSTMENT` の 24 バイトと、受ける値の範囲。範囲は CI の Windows で全部の欄の 0 から 0xFFFF までの値を
//! 一度試して決め (Actions の run 52990978179)、境目の値を guest/smalldc.golden に残す。

use sake_save::Save;

/// 構造体の大きさ。
const SIZE: u16 = 24;
/// 覚える旗: `CA_NEGATIVE` と `CA_LOG_FILTER`。他のビットは落とす。
const FLAGS: u16 = 3;
/// 一番大きい光源の番号。
const LAST_ILLUMINANT: u16 = 8;
/// ガンマの受ける下の端と上の端。
const GAMMA: std::ops::RangeInclusive<u16> = 1344..=65000;
/// 黒の基準の上の端。
const LAST_BLACK: u16 = 4000;
/// 白の基準の受ける範囲。
const WHITE: std::ops::RangeInclusive<u16> = 6000..=10000;
/// コントラスト・明るさ・鮮やかさ・色合いの受ける範囲。
const LEVEL: std::ops::RangeInclusive<i16> = -100..=100;

/// 受ける値だけを持つ色調整。欄は `COLORADJUSTMENT` の順の語で、大きさの語は持たない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ColorAdjustment {
    flags: u16,
    illuminant: u16,
    gamma: [u16; 3],
    black: u16,
    white: u16,
    levels: [i16; 4],
}

impl ColorAdjustment {
    /// 作った DC の値: 色を変えない。
    pub const NEUTRAL: Self = Self { flags: 0, illuminant: 0, gamma: [10000; 3], black: 0, white: 10000, levels: [0; 4] };

    /// 構造体のバイトを読む。範囲の外の欄があれば `None`。
    ///
    /// # 契約
    /// - 後: 受けた値は `bytes` で同じバイトに戻る (旗の下 2 ビットの他は落ちる) @test(crate::dc::small::tests::a_taken_adjustment_is_read_back)
    #[must_use]
    pub fn parse(bytes: [u8; 24]) -> Option<Self> {
        let [s0, s1, f0, f1, i0, i1, r0, r1, g0, g1, b0, b1, k0, k1, w0, w1, c0, c1, l0, l1, v0, v1, t0, t1] = bytes;
        let gamma = [u16::from_le_bytes([r0, r1]), u16::from_le_bytes([g0, g1]), u16::from_le_bytes([b0, b1])];
        let levels = [i16::from_le_bytes([c0, c1]), i16::from_le_bytes([l0, l1]), i16::from_le_bytes([v0, v1]), i16::from_le_bytes([t0, t1])];
        let read = Self {
            flags: u16::from_le_bytes([f0, f1]) & FLAGS,
            illuminant: u16::from_le_bytes([i0, i1]),
            gamma,
            black: u16::from_le_bytes([k0, k1]),
            white: u16::from_le_bytes([w0, w1]),
            levels,
        };
        let taken = u16::from_le_bytes([s0, s1]) == SIZE
            && read.illuminant <= LAST_ILLUMINANT
            && gamma.iter().all(|value| GAMMA.contains(value))
            && read.black <= LAST_BLACK
            && WHITE.contains(&read.white)
            && levels.iter().all(|value| LEVEL.contains(value));
        taken.then_some(read)
    }

    /// 構造体のバイト。
    #[must_use]
    pub fn bytes(self) -> [u8; 24] {
        let [s0, s1] = SIZE.to_le_bytes();
        let [f0, f1] = self.flags.to_le_bytes();
        let [i0, i1] = self.illuminant.to_le_bytes();
        let [[r0, r1], [g0, g1], [b0, b1]] = self.gamma.map(u16::to_le_bytes);
        let [k0, k1] = self.black.to_le_bytes();
        let [w0, w1] = self.white.to_le_bytes();
        let [[c0, c1], [l0, l1], [v0, v1], [t0, t1]] = self.levels.map(i16::to_le_bytes);
        [s0, s1, f0, f1, i0, i1, r0, r1, g0, g1, b0, b1, k0, k1, w0, w1, c0, c1, l0, l1, v0, v1, t0, t1]
    }
}
