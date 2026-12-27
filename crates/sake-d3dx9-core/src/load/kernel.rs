//! 大きさを変えるときの、軸ごとの元の番と重み。

use super::*;

/// 一つの軸の、書く位置ごとの (元の番, 重み) の並び。
pub type Taps = Vec<Vec<(u32, f32)>>;

/// 一つの軸の大きさの変え方。
#[derive(Clone, Copy, Debug)]
pub struct Axis {
    /// 元の個数。
    pub from: u32,
    /// 書く個数。
    pub to: u32,
    /// 端で折り返すか。
    pub mirror: bool,
    /// どの軸もちょうど半分 (か 1 から 1) か。
    pub halved: bool,
}

/// 元の `from` 個を書く `to` 個にする軸の重み。
///
/// # 契約
/// - 後: `to` 個。元の番は `from` より小さい @test(kernels_stay_inside_the_source) 重みの和は、NONE の範囲の外を除いて 1 @test(kernel_weights_add_up_to_one)
#[must_use]
pub fn kernel(kind: Kind, Axis { from, to, mirror, halved }: Axis) -> Taps {
    if from == 0 {
        return (0..to).map(|_| Vec::new()).collect();
    }
    (0..to)
        .map(|at| match kind {
            Kind::None => (at < from).then_some((at, 1.0)).into_iter().collect(),
            Kind::Point => point(at, from, to),
            Kind::Linear => linear(at, from, to, mirror),
            Kind::Box if halved => boxed(at, from, to),
            Kind::Triangle | Kind::Box => triangle(at, from, to, mirror),
        })
        .collect()
}

/// どの軸もちょうど半分 (か 1 から 1) か。
///
/// # 契約
/// - 後: 上の通り @test(only_exact_halves_use_the_box)
#[must_use]
pub fn halved(from: Size<u32>, to: Size<u32>) -> bool {
    <[u32; 2]>::from(from).into_iter().zip(<[u32; 2]>::from(to)).all(|(from, to)| (from == 1 && to == 1) || to.checked_mul(2) == Some(from))
}

/// 元の番 `at` を、範囲の中へ折り返すか回して入れる。
pub(super) fn wrapped(at: i64, from: u32, mirror: bool) -> u32 {
    let from = i64::from(from).max(1);
    let inside = if mirror {
        let span = from.saturating_mul(2);
        let at = at.rem_euclid(span);
        if at < from { at } else { span.saturating_sub(1).saturating_sub(at) }
    } else {
        at.rem_euclid(from)
    };
    u32::clamped(inside)
}

/// 点: 16.16 の固定小数の刻みの、切り捨ての番。
pub(super) fn point(at: u32, from: u32, to: u32) -> Vec<(u32, f32)> {
    let step = (u64::from(from) << 16).checked_div(u64::from(to)).absent(Absent::DividedByZero, 0);
    let index = u32::clamped(u64::from(at).saturating_mul(step) >> 16);
    vec![(index.min(from.saturating_sub(1)), 1.0)]
}

/// 線形: 書く画素の中心の元の位置 `(at + 1/2) * from / to - 1/2` を単精度で丸めた両隣。
pub(super) fn linear(at: u32, from: u32, to: u32, mirror: bool) -> Vec<(u32, f32)> {
    let twice = i64::from(at).saturating_mul(2).saturating_add(1);
    let above = twice.saturating_mul(i64::from(from));
    let below = i64::from(to).saturating_mul(2);
    // 正確な位置の床。単精度で丸めた位置は、整数から 1 / (2 * to) より近づかないので、床は変わらない。
    let first = above.saturating_sub(i64::from(to)).div_euclid(below.max(1));
    let center = narrow(f64::from(nearest_f32(above)) / f64::from(nearest_f32(below.max(1))));
    let part = narrow(f64::from(center) - 0.5 - f64::from(nearest_f32(first)));
    vec![(wrapped(first, from, mirror), 1.0 - part), (wrapped(first.saturating_add(1), from, mirror), part)]
}

/// 箱: 隣り合う二つの平均。1 から 1 はそのまま。
pub(super) fn boxed(at: u32, from: u32, to: u32) -> Vec<(u32, f32)> {
    if from == to {
        return vec![(at, 1.0)];
    }
    let first = at.saturating_mul(2);
    vec![(first.min(from.saturating_sub(1)), 0.5), (first.saturating_add(1).min(from.saturating_sub(1)), 0.5)]
}

/// 三角: 書く画素が元で覆う範囲 `[at * from / to, (at + 1) * from / to]` に、元の画素 `u` の中心 `u + 1/2` を頂とする半幅 1 の三角が
/// 重なる面積を、範囲の幅で割った重み。
pub(super) fn triangle(at: u32, from: u32, to: u32, mirror: bool) -> Vec<(u32, f32)> {
    // 長さは 2 * to 倍した整数で数える。
    let (from_long, to_long) = (i64::from(from), i64::from(to));
    let start = i64::from(at).saturating_mul(from_long).saturating_mul(2);
    let end = start.saturating_add(from_long.saturating_mul(2));
    let half = to_long.saturating_mul(2);
    let below = i64::from(at).saturating_mul(from_long).div_euclid(to_long.max(1)).saturating_sub(2);
    let above = i64::from(at).saturating_add(1).saturating_mul(from_long).div_euclid(to_long.max(1)).saturating_add(2);
    let whole = nearest_f32(to_long.saturating_mul(from_long).saturating_mul(8));
    let mut taps: Vec<(u32, f32)> = Vec::new();
    for texel in below..=above {
        let center = texel.saturating_mul(2).saturating_add(1).saturating_mul(to_long);
        let area = covered(end.saturating_sub(center), half).saturating_sub(covered(start.saturating_sub(center), half));
        if area <= 0 {
            continue;
        }
        let weight = narrow(f64::from(nearest_f32(area)) / f64::from(whole));
        let index = wrapped(texel, from, mirror);
        match taps.iter_mut().find(|(seen, _)| *seen == index) {
            Some((_, sum)) => *sum += weight,
            None => taps.push((index, weight)),
        }
    }
    taps
}

/// 半幅 `half` の三角の、頂から `at` の位置より左の面積の `2 * half^2` 倍。
pub(super) const fn covered(at: i64, half: i64) -> i64 {
    let all = half.saturating_mul(half).saturating_mul(2);
    if at <= half.saturating_neg() {
        0
    } else if at <= 0 {
        let from = at.saturating_add(half);
        from.saturating_mul(from)
    } else if at < half {
        let left = half.saturating_sub(at);
        all.saturating_sub(left.saturating_mul(left))
    } else {
        all
    }
}
