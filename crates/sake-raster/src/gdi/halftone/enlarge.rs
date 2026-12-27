//! 伸ばす向きの重み。

use super::*;

/// 混在の伸縮の伸ばす軸の重み。同じ大きさは一画素、ちょうど 2 倍は線形補間、他は覆う面積で先の解像度にしてから
/// 左右対称の核で均す。
///
/// # 契約
/// - 後: 出力の位置ごとに重みの和は 8192 @test(enlarged_weights_sum_to_the_quantum)
pub(super) fn enlarge(source: usize, to: usize) -> Vec<Taps> {
    if to == source {
        return (0..to).map(|i| vec![(i, QUANTUM)]).collect();
    }
    if to == source.saturating_mul(2) {
        return (0..to).map(|i| doubled(i, source, to)).collect();
    }
    smoothed(source, to)
}

/// ちょうど 2 倍の線形補間の重み (中央の位置を使い、半分は上に丸める)。
///
/// # 契約
/// - 後: 元の中の二つの位置に、和が 8192 の重み @kani(doubled_weights_sum_to_the_quantum)
pub(super) fn doubled(i: usize, source: usize, to: usize) -> Taps {
    let den = i64::clamped(to).saturating_mul(2);
    let num = i64::clamped(i).saturating_mul(2).saturating_add(1).saturating_mul(i64::clamped(source)).saturating_sub(i64::clamped(to));
    let last = i64::clamped(source).saturating_sub(1);
    let clamped = num.clamp(0, last.saturating_mul(den));
    let low = clamped.checked_div(den).absent_default(Absent::DividedByZero);
    let rest = clamped.checked_rem(den).absent_default(Absent::DividedByZero);
    let near = QUANTUM.saturating_mul(2).saturating_mul(den.saturating_sub(rest)).saturating_add(den).checked_div(den.saturating_mul(2)).absent_default(Absent::DividedByZero);
    vec![(usize::clamped(low), near), (usize::clamped(low.saturating_add(1).min(last)), QUANTUM.saturating_sub(near))]
}

/// 核の値: 中央から `u` 画素で、x = 1−u を半画素の内側は 1/√2 乗、外側は √2 乗する。
pub(super) fn kernel(u: f64) -> f64 {
    if u >= 1.0 {
        return 0.0;
    }
    let x = 1.0 - u;
    if libm::fabs(u - 0.5) < 1e-9 {
        return x;
    }
    libm::pow(x, if u < 0.5 { std::f64::consts::FRAC_1_SQRT_2 } else { std::f64::consts::SQRT_2 })
}

pub(super) fn float(v: usize) -> f64 {
    f64::from(u32::clamped(v))
}

/// `v` 以上の最も小さい 0 から 8192 の整数。
pub(super) fn ceiling(v: f64) -> i64 {
    let (mut low, mut high) = (0_u32, 8192_u32);
    while low < high {
        let middle = low.midpoint(high);
        if f64::from(middle) < v {
            low = middle.saturating_add(1);
        } else {
            high = middle;
        }
    }
    i64::from(low)
}

/// 面積の再抽出を対称な核で均した重み。累積の重みを切り上げて 8192 の分け前にする。
pub(super) fn smoothed(source: usize, to: usize) -> Vec<Taps> {
    let ratio = float(to) / float(source);
    let reach = to.saturating_add(source).saturating_sub(1).checked_div(source).absent_default(Absent::DividedByZero).saturating_sub(1);
    let fir: Vec<f64> = (0..=reach).map(|k| kernel(float(k) / ratio)).collect();
    let total: f64 = fir.iter().enumerate().map(|(k, w)| if k == 0 { *w } else { 2.0 * w }).sum();
    // 先の画素ごとに下の元の画素と、その面積の割合。
    let cover: Vec<Vec<(usize, f64)>> = (0..to)
        .map(|x| {
            let low = float(x) / ratio;
            let high = float(x.saturating_add(1)) / ratio;
            (0..source)
                .filter_map(|j| {
                    let overlap = high.min(float(j.saturating_add(1))) - low.max(float(j));
                    (overlap > 0.0).then_some((j, overlap * ratio))
                })
                .collect()
        })
        .collect();
    let taps = fir.len().saturating_sub(1);
    (0..to)
        .map(|x| {
            let mut weights = sake_ordered::BTreeMap::<usize, f64>::new();
            let first = i64::clamped(taps).saturating_neg();
            for k in first..=i64::clamped(taps) {
                let weight = fir.get(usize::clamped(k.saturating_abs())).copied().absent_default(Absent::PastEnd) / total;
                if weight == 0.0 {
                    continue;
                }
                let at = usize::clamped(i64::clamped(x).saturating_add(k).clamp(0, i64::clamped(to).saturating_sub(1)));
                for &(j, share) in cover.get(at).map(Vec::as_slice).absent(Absent::PastEnd, &[][..]) {
                    *weights.entry(j).or_insert(0.0) += weight * share;
                }
            }
            let count = weights.len();
            let mut sum = 0.0;
            let mut before = 0;
            weights
                .into_iter()
                .enumerate()
                .map(|(index, (j, value))| {
                    sum += value * 8192.0;
                    let cumulative = if index.saturating_add(1) == count { QUANTUM } else { ceiling(sum - 1e-7) };
                    let share = cumulative.saturating_sub(before);
                    before = cumulative;
                    (j, share)
                })
                .collect()
        })
        .collect()
}
