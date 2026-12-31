//! 面積と高品質の補間の重み。

use super::*;

/// 面積の平均の重さ: 源は画素の初めの値から次の画素の値へ線形に変わるとみなし、出力の画素に写る範囲を平均する。
///
/// # 契約
/// - 後: 整数の重さに、源と出力の長さの積の逆数を単精度で掛けた重さ。読む画素は初めて現れた順 @test(pictures_match_the_measured_rules)
pub(crate) fn fant(side: Side) -> Vec<Vec<Tap<f32>>> {
    // 源の画素の幅を `to`、出力の画素の幅を `from` とする整数の目盛りで、二つの列の境目を順にたどる。積は 2^48 まで。
    let (inner, outer) = (u64::from(side.to), u64::from(side.from));
    let part = 1.0 / real(outer.wrapping_mul(inner));
    let mut made = Vec::new();
    for at in side.made() {
        let start = u64::from(at).wrapping_mul(outer);
        let mut pixel = start.checked_div(inner).absent(Absent::DividedByZero, 0);
        // 源の画素の残りと、出力の画素の残り。
        let mut rest = inner.wrapping_sub(start.wrapping_sub(pixel.wrapping_mul(inner)));
        let mut left = outer;
        let mut taps: Vec<Tap<u64>> = Vec::new();
        while left > 0 && inner > 0 {
            let step = rest.min(left);
            let (near, next) = (side.edge(pixel.cast_signed()), side.edge(pixel.cast_signed().wrapping_add(1)));
            put(&mut taps, near, rest.wrapping_mul(step));
            put(&mut taps, next, inner.wrapping_sub(rest).wrapping_mul(step));
            left = left.wrapping_sub(step);
            rest = inner;
            pixel = pixel.wrapping_add(1);
        }
        let mut weighed = Vec::with_capacity(taps.len());
        for tap in taps {
            weighed.push(Tap { at: tap.at, weight: real(tap.weight) * part });
        }
        made.push(weighed);
    }
    made
}

/// 番目 `at` の重さを足す。初めての番目なら終わりに加える。
///
/// # 契約
/// - 後: `at` の重さが `weight` だけ増えた並び @test(pictures_match_the_measured_rules)
#[flux_rs::spec(fn(&mut Vec<Tap<u64>>, u32, u64))]
pub(super) fn put(taps: &mut Vec<Tap<u64>>, at: u32, weight: u64) {
    // 番目は減らないので、同じ番目があるなら終わりの二つのどちらか。
    for tap in taps.iter_mut().rev().take(2) {
        if tap.at == at {
            tap.weight = tap.weight.wrapping_add(weight);
            return;
        }
    }
    taps.push(Tap { at, weight });
}

/// 整数に最も近い単精度。
///
/// # 契約
/// - 前: 2^53 まで
/// - 後: 最も近い単精度 (中央は偶数) @test(reals_are_the_nearest)
pub(super) fn real(value: u64) -> f32 {
    let [a, b, c, d, e, f, g, h] = value.to_le_bytes();
    let (low, high) = (u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h]));
    narrow(f64::from(high) * 4_294_967_296.0 + f64::from(low))
}

/// 符号つきの整数に最も近い単精度。
///
/// # 契約
/// - 後: 最も近い単精度 (中央は偶数) @test(reals_are_the_nearest)
pub(crate) fn signed(value: i64) -> f32 {
    let size = real(value.unsigned_abs());
    if value < 0 { -size } else { size }
}

/// 高品質の三次の、距離 `far` の重さ (`part` は半径の逆数)。
///
/// # 契約
/// - 後: 距離 0 は 1。他は距離と逆数の積の三次の重さ (a = -1/2) を、単精度で一つずつ計算した値。2 以上は 0 @test(pictures_match_the_measured_rules)
pub(super) fn kernel(far: f32, part: f32) -> f32 {
    let far = far.abs() * part;
    if far >= 2.0 {
        0.0
    } else if far < 1.0 {
        ((1.5 * far - 2.5) * far) * far + 1.0
    } else {
        ((-0.5 * far + 2.5) * far - 4.0) * far + 2.0
    }
}

/// 高品質の三次の、一つの辺の計算。
#[derive(Clone, Copy, Debug)]
pub(super) struct Wide {
    /// 源と出力の長さの比。
    pub(super) scale: f32,
    /// 重さの広がり。
    pub(super) radius: f32,
    /// 重さを求める画素の数。
    pub(super) reach: u32,
    /// 読む画素の数。
    pub(super) slots: u32,
}

impl Wide {
    /// 辺 `side` の計算。
    ///
    /// # 契約
    /// - 後: 縮めるなら比に合わせて広がり、読む数は源の長さまで @test(pictures_match_the_measured_rules)
    pub(super) fn of(side: Side) -> Wide {
        let scale = real(u64::from(side.from)) / real(u64::from(side.to));
        let radius = if scale > 1.0 { scale } else { 1.0 };
        // 比は 2^24 までなので、読む数は 2^26 と 1 まで。
        let reach = if side.from < side.to { 6 } else { whole(f64::from(((scale + scale) + (scale + scale)).ceil())).wrapping_add(1) };
        Wide { scale, radius, reach, slots: reach.min(side.from) }
    }

    /// 出力の画素 `at` の中心と、重さの初めの番目と、読む初めの番目。
    ///
    /// # 契約
    /// - 後: 読む初めの番目は、窓が源の中に収まる所 @test(high_quality_windows_stay_inside)
    pub(super) fn place(self, side: Side, at: u32) -> (f32, i64, i64) {
        let center = (real(u64::from(at)) + 0.5) * self.scale;
        // 初めの番目は -(2^25) 以上なので、2^26 を足して切り捨てる。
        let first = i64::from(whole(f64::from((center - (self.radius + self.radius)).floor()) + 67_108_864.0)).wrapping_sub(0x400_0000);
        (center, first, first.min(i64::from(side.from).wrapping_sub(i64::from(self.slots))).max(0))
    }
}

/// 出力の画素 `at` の高品質の三次が読む画素。
///
/// # 契約
/// - 後: [`high_quality`] の重さの番目の全て @test(high_quality_windows_stay_inside)
pub(crate) fn windows(side: Side, at: u32) -> core::ops::RangeInclusive<u32> {
    let wide = Wide::of(side);
    let (_, _, start) = wide.place(side, at);
    side.edge(start)..=side.edge(start.wrapping_add(i64::from(wide.slots)).wrapping_sub(1))
}

/// 高品質の三次の重さ: 縮めるなら比に合わせて広がり、窓は源の中に収める。
///
/// # 契約
/// - 後: 窓の番目の順の重さ。端の外の重さは端の画素に足し、和で割る @test(pictures_match_the_measured_rules)
pub(crate) fn high_quality(side: Side) -> Vec<Vec<Tap<f32>>> {
    let wide = Wide::of(side);
    let Wide { radius, reach, slots, .. } = wide;
    let part = 1.0 / radius;
    let mut made = Vec::new();
    for at in side.made() {
        let (center, first, start) = wide.place(side, at);
        let base = signed(first) + 0.5;
        let mut taps = Vec::new();
        for slot in 0..slots {
            taps.push(Tap { at: side.edge(start.wrapping_add(i64::from(slot))), weight: 0.0_f32 });
        }
        let mut sum = 0.0;
        for step in 0..reach {
            let weight = kernel((real(u64::from(step)) + base) - center, part);
            let slot = i64::from(side.edge(first.wrapping_add(i64::from(step)))).wrapping_sub(start);
            let [a, b, c, d, ..] = slot.clamp(0, i64::from(slots.saturating_sub(1))).to_le_bytes();
            let slot = u32::from_le_bytes([a, b, c, d]);
            if let Some(tap) = taps.get_mut(crate::place::index(slot)) {
                tap.weight += weight;
            }
            sum += weight;
        }
        if sum > 0.0 {
            for tap in &mut taps {
                tap.weight /= sum;
            }
        }
        made.push(taps);
    }
    made
}
