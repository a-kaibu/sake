//! 大きさの違う矩形への写しの、画素の取り方。
//!
//! 実機 (guest/d3d9stretch.golden の面の全体のハッシュと一致): 元の位置は、元の長さを先の長さで割って最も近い 1/65536 へ丸めた歩幅で
//! 進む。点の取り方は画素の中心のある画素を取る。線形の取り方は重みを 1/256 へ丸め、縦に混ぜて 8 ビットへ、次に横に混ぜて
//! 8 ビットへ、どちらも半分を上へ丸める。隣の画素は元の矩形の外でも面の中なら読み、面の端では端の画素を読む。

use crate::guest::host_len;
use crate::win::drawing::Filter;

/// 位置の 1 画素の細かさ。
const ONE: u32 = 1 << 16;
/// 混ぜる重みの全て。
const WHOLE: u32 = 256;

/// 先の一画素が読む、元の一方向の画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Reach {
    /// 手前の画素。
    near: usize,
    /// 隣の画素。
    far: usize,
    /// 隣の画素の重み ([`WHOLE`] が全て)。
    weight: u32,
}

/// 一方向の写し: `start` からの `len` 個の画素を、`made` 個の画素にする。
#[derive(Clone, Copy, Debug)]
pub(super) struct Axis {
    /// 元の始まり。
    pub(super) start: u32,
    /// 元の長さ。
    pub(super) len: u32,
    /// 先の長さ。
    pub(super) made: u32,
    /// 元の面の長さ。
    pub(super) whole: u32,
}

impl Axis {
    /// 先の `index` 番の画素が読む元の画素。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の画素と重みで、番号は面の中 @test(sake::guests d3d9stretch::the_default_host_matches_windows) @kani(d3d9_scaled_reach_stays_inside)
    ///
    /// 篩型で絞らない: 番号はどの値でも (面の中へ止める)
    #[flux_rs::spec(fn(&Self, u32, Filter) -> Reach)]
    fn reach(&self, index: u32, filter: Filter) -> Reach {
        let Axis { start, len, made, whole } = *self;
        let step = len.saturating_mul(2).saturating_mul(ONE).saturating_add(made).checked_div(made.saturating_mul(2)).unwrap_or(0);
        let center = start.saturating_mul(ONE).saturating_add(step.saturating_mul(index.saturating_mul(2).saturating_add(1)) >> 1);
        let inside = |at: u32| host_len(at.min(whole.saturating_sub(1)));
        match filter {
            Filter::Point => {
                let near = inside(center / ONE);
                Reach { near, far: near, weight: 0 }
            }
            // 初めの画素の中心より手前では、隣も初めの画素になる。
            Filter::Linear => center.checked_sub(ONE / 2).map_or(Reach { near: 0, far: 0, weight: 0 }, |at| {
                let near = at / ONE;
                Reach { near: inside(near), far: inside(near.saturating_add(1)), weight: (at % ONE).saturating_add(128) / (ONE / WHOLE) }
            }),
        }
    }

    /// 先の全ての画素の [`Axis::reach`]。
    ///
    /// # 契約
    /// - 後: 先の長さの並び @test(sake::guests d3d9stretch::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 長さはどの値でも (面の中へ止める)
    #[flux_rs::spec(fn(&Self, Filter) -> Vec<Reach>)]
    fn reaches(&self, filter: Filter) -> Vec<Reach> {
        (0..self.made).map(|index| self.reach(index, filter)).collect()
    }
}

/// `near` と `far` を、`far` の重み `weight` で混ぜた値。
///
/// # 契約
/// - 後: 半分を上へ丸めた 8 ビットの値で、二つの値の間 @test(sake::guests d3d9stretch::the_default_host_matches_windows) @kani(d3d9_scaled_blend_stays_between)
///
/// 篩型で絞らない: 重みは [`Reach`] が 256 まで
#[flux_rs::spec(fn(u8, u8, u32) -> u8)]
fn blend(near: u8, far: u8, weight: u32) -> u8 {
    let [near, far] = [near, far].map(u32::from);
    let sum = near.saturating_mul(WHOLE.saturating_sub(weight)).saturating_add(far.saturating_mul(weight)).saturating_add(WHOLE >> 1);
    let [_, value, ..] = sum.to_le_bytes();
    value
}

/// 面の画素 `pixels` (一行は `pitch` バイト) の矩形を、横 `across` と縦 `down` の大きさに変えた、行の詰まった画素。
///
/// # 契約
/// - 後: 冒頭の規則の画素 @test(sake::guests d3d9stretch::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (並びの中だけを読む)
#[flux_rs::spec(fn(&[u8], u32, Axis, Axis, Filter) -> Vec<u8>)]
pub(super) fn scaled(pixels: &[u8], pitch: u32, across: Axis, down: Axis, filter: Filter) -> Vec<u8> {
    let (columns, rows) = (across.reaches(filter), down.reaches(filter));
    let line = |row: usize| pixels.chunks_exact(host_len(pitch).max(1)).nth(row).unwrap_or_default().as_chunks::<4>().0;
    let mut made = Vec::with_capacity(columns.len().saturating_mul(rows.len()).saturating_mul(4));
    for row in rows {
        let (above, below) = (line(row.near), line(row.far));
        let column = |at: usize| {
            let [mut upper, lower] = [above, below].map(|line| line.get(at).copied().unwrap_or_default());
            for (value, under) in upper.iter_mut().zip(lower) {
                *value = blend(*value, under, row.weight);
            }
            upper
        };
        for reach in &columns {
            let mut pixel = column(reach.near);
            if reach.weight != 0 {
                for (value, beside) in pixel.iter_mut().zip(column(reach.far)) {
                    *value = blend(*value, beside, reach.weight);
                }
            }
            made.extend_from_slice(&pixel);
        }
    }
    made
}

#[cfg(kani)]
mod proofs;
