//! 異方性の取り方: 画素の跡の長い向きに点を並べて平均する (guest/d3d11aniso.golden)。
//!
//! 2×2 の画素の組の、右の一歩と下の一歩のうち長い方を軸にする (同じなら下)。使う上限は、取り方の上限以下の一番大きい 2 の冪。
//! 引き伸ばしは長さの二乗を二つの一歩の張る面積で割った値で、軸の長さ (短い向きは 1 テクセルより細く数えない) と使う上限で止める。
//! 段は長さを引き伸ばしで割った長さから選ぶ。点は、混ぜる二つの段のそれぞれで、その段のテクセルを単位にして軸に並べる:
//! 引き伸ばしが 1 なら真ん中の一点、2 以下なら真ん中から (引き伸ばし - 1) / 2 だけ前後の二点、それより大きければ
//! 引き伸ばし / (使う上限 + 1) ごとに使う上限の数の点。二つ目より後の点は、前の点の座標 (テクスチャ全体を 1 とする単位) に
//! 一歩を単精度で足して置く (座標が大きいと丸めが積もる。guest/d3d11anisofar.golden)。段ごとに点を同じ重みで足してから、段を混ぜる。
//! 渡した傾き (sample_d) では跡が画素ごとに違うので、2×2 の組に引き伸ばしが 2 より大きい画素があれば、組の全ての画素が
//! 使う上限の数の点を使う (guest/d3d11grad.golden の skew_ と mix_)。

use super::*;
use super::mixing::across;
use crate::shading::program::PARTS;
use crate::shading::run::LANES;

/// 一つの画素の跡。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Footprint {
    /// 1/256 の段。
    pub(super) lod: f32,
    /// 軸の向き (0 番の段のテクセルの単位で長さ 1)。
    direction: [f32; 2],
    /// 引き伸ばし。1 以上。
    ratio: f32,
    /// 引き伸ばしが 2 より大きいときの点の数。
    most: u16,
    /// 同じ 2×2 の組に引き伸ばしが 2 より大きい画素があるか。あれば組の全ての画素が同じ数の点を使う。
    crowded: bool,
}

/// 取り方の上限 `limit` 以下の一番大きい 2 の冪。
///
/// # 契約
/// - 後: 1 以上 @test(footprints_follow_the_longer_step)
const fn power_below(limit: u8) -> u16 {
    match limit {
        0 | 1 => 1,
        2 | 3 => 2,
        4..=7 => 4,
        8..=15 => 8,
        _ => 16,
    }
}

/// 右の一歩 `across` と下の一歩 `down` (0 番の段のテクセルの単位) の跡。
///
/// # 契約
/// - 後: 冒頭の規則の段と引き伸ばし @test(footprints_follow_the_longer_step)
pub(super) fn footprint(across: [f32; 2], down: [f32; 2], limit: u8) -> Footprint {
    let square = |[x, y]: [f32; 2]| x * x + y * y;
    let [first, second] = [square(across), square(down)];
    let ([x, y], length) = if second >= first { (down, second) } else { (across, first) };
    let [ax, ay] = across;
    let [dx, dy] = down;
    let area = (ax * dy - ay * dx).abs();
    let most = power_below(limit);
    // 傾きが無い (長さが 0 に潰れる) か、長さと面積がどちらも無限になる跡は、0 番の段を一点で読む (guest/d3d11grad.golden の still_)。
    if length <= 0.0 || (length / area).is_nan() {
        return Footprint { lod: math::level(0.0), direction: [0.0, 0.0], ratio: 1.0, most, crowded: false };
    }
    let along = length.sqrt();
    let ratio = (length / area).min(along).min(f32::from(most)).max(1.0);
    Footprint { lod: math::level(length / (ratio * ratio)), direction: [x / along, y / along], ratio, most, crowded: ratio > 2.0 }
}

impl Footprint {
    /// 点の数。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の数 @test(footprints_follow_the_longer_step)
    pub(super) fn count(&self) -> u16 {
        if self.crowded {
            self.most
        } else if self.ratio <= 1.0 {
            1
        } else if self.ratio <= 2.0 {
            2
        } else {
            self.most
        }
    }

    /// 大きさ `size` の段で、真ん中の座標 `at` のまわりの点の座標。初めの [`Footprint::count`] 個を使う。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の並び @test(footprints_follow_the_longer_step) @test(sake::guests d3d11anisofar::the_default_host_matches_windows)
    fn taps(&self, at: [f32; 2], size: [f32; 2]) -> [[f32; 2]; 16] {
        let Footprint { direction: [x, y], ratio, most, .. } = *self;
        let (first, gap) = match self.count() {
            1 => (0.0, 0.0),
            2 => ((ratio - 1.0) * -0.5, ratio - 1.0),
            _ => {
                let gap = ratio / (f32::from(most) + 1.0);
                ((f32::from(most) - 1.0) * -0.5 * gap, gap)
            }
        };
        let [u, v] = at;
        let [width, height] = size;
        let [across, down] = [x * gap / width, y * gap / height];
        let mut next = [u + x * first / width, v + y * first / height];
        let mut made = [at; 16];
        for tap in &mut made {
            *tap = next;
            let [u, v] = next;
            next = [u + across, v + down];
        }
        made
    }

    /// 大きさ `size` の段の、点ごとの標本 `load` をまとめた値。
    ///
    /// # 契約
    /// - 後: 重みの付く取り方は隣り合う二点ずつの半分の和、選ぶ取り方は小さいか大きい値を、一つになるまで繰り返した値 @test(sake::guests d3d11compare::the_default_host_matches_windows) @test(footprints_follow_the_longer_step) @test(sake::guests d3d11aniso::the_default_host_matches_windows)
    pub(super) fn gathered<T: Mixed + Default, F: Fn([f32; 2]) -> Four<T>>(&self, reduction: Reduction, size: [f32; 2], at: [f32; 2], load: F) -> Four<T> {
        let mut found = [[T::default(); PARTS]; 16];
        let mut count = usize::from(self.count());
        for (tap, found) in self.taps(at, size).into_iter().take(count).zip(found.iter_mut()) {
            *found = load(tap);
        }
        while count > 1 {
            count >>= 1;
            for place in 0..count {
                let even = place.saturating_mul(2);
                let [first, second] = [even, even.saturating_add(1)].map(|at| found.get(at).copied().absent(Absent::PastEnd, [T::default(); PARTS]));
                if let Some(found) = found.get_mut(place) {
                    *found = match reduction {
                        Reduction::Weighted | Reduction::Compare(_) => halves(first, second),
                        // どちらの点にも重みがある。
                        Reduction::Minimum | Reduction::Maximum => across(reduction, first, second, STEPS / 2),
                    };
                }
            }
        }
        let [first, ..] = found;
        first
    }
}

/// 要素ごとの半分の和。
///
/// # 契約
/// - 後: 要素ごとの [`Mixed::halves`]
fn halves<T: Mixed>(mut first: Four<T>, second: Four<T>) -> Four<T> {
    for (first, second) in first.iter_mut().zip(second) {
        *first = first.halves(second);
    }
    first
}

/// 座標 `at` の 2×2 の画素の組ごとの跡。`size` は 0 番の段の大きさ。
///
/// # 契約
/// - 後: 並びごとに同じ組は同じ跡 @test(sake::guests d3d11aniso::the_default_host_matches_windows)
pub(super) fn footprints(at: &Register, size: [f32; 2], limit: u8) -> [Footprint; LANES] {
    let [u, v, _, _] = at;
    let mut made = [Footprint::default(); LANES];
    let value = |lane: &Lane, place: usize| f32::from_bits(lane.get(place).copied().absent(Absent::PastEnd, 0));
    let [width, height] = size;
    for left in (0..ACROSS).step_by(2) {
        let (right, below) = (left.saturating_add(1), left.saturating_add(ACROSS));
        let step = |to: usize| [value(u, to) * width - value(u, left) * width, value(v, to) * height - value(v, left) * height];
        let found = footprint(step(right), step(below), limit);
        for at in [left, right, below, below.saturating_add(1)] {
            if let Some(made) = made.get_mut(at) {
                *made = found;
            }
        }
    }
    made
}

/// 渡した傾きの跡の点の数を、2×2 の画素の組でそろえる。
///
/// # 契約
/// - 後: 組のどれかが引き伸ばし 2 より大きければ、組の全てが上限の数の点を使う @test(sake::guests d3d11grad::the_default_host_matches_windows)
pub(super) fn crowd(found: &mut [Footprint; LANES]) {
    for left in (0..ACROSS).step_by(2) {
        let quad = [left, left.saturating_add(1), left.saturating_add(ACROSS), left.saturating_add(ACROSS).saturating_add(1)];
        let crowded = quad.iter().any(|&at| found.get(at).is_some_and(|own| own.ratio > 2.0));
        for at in quad {
            if let Some(own) = found.get_mut(at) {
                own.crowded = crowded;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn footprints_follow_the_longer_step() {
        let found = footprint([8.0, 0.0], [0.0, 1.0], 16);
        assert_eq!((found.ratio, found.lod, found.direction, found.count()), (8.0, 0.0, [1.0, 0.0], 16));
        let slow = footprint([0.0, 2.0], [1.0, 0.0], 16);
        assert_eq!((slow.ratio, slow.count()), (2.0, 2));
        assert_eq!(slow.taps([0.0, 0.0], [1.0, 1.0]).first(), Some(&[0.0, -0.5]));
        assert_eq!((footprint([8.0, 0.0], [0.0, 1.0], 6).count(), footprint([8.0, 0.0], [0.0, 1.0], 6).lod), (4, 1.0));
        assert_eq!(footprint([0.5, 0.0], [0.0, 0.25], 16).count(), 1);
        assert_eq!(found.gathered(Reduction::Weighted, [8.0, 8.0], [0.0, 0.0], |_| [1.0_f32; 4]), [1.0; 4]);
    }
}
