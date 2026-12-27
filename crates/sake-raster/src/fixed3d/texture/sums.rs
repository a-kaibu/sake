//! 線形の混ぜの重みの和と、その割合への直し方。

use super::*;

/// 線形の混ぜの重みの和。
#[derive(Clone, Copy, Debug)]
pub(in crate::fixed3d) enum Weighted {
    /// 8 ビットの形式: 255 が全ての値の、重みの和の倍。
    Whole(Rgba<u32>),
    /// 他の形式: 割合。
    Real(Rgba),
}

/// 整数の重みの和を割合にするときの、255 分の一に足りない端数の扱い (D3D8.TEX.SUMS)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::fixed3d) enum Sums {
    /// 切り捨てる。答えを作る演算が、どれも引数を選ぶだけのとき。
    Floored,
    /// 1/128 の刻みへ切り捨てる。
    Kept,
}

impl Sums {
    /// 重みの和 `sum` の割合。`whole` は全ての重み。
    ///
    /// # 契約
    /// - 後: 255 が全ての値で、端数は切り捨てるか、1/128 の刻みへ切り捨てる @test(sake::guests d3d8rules::the_default_host_matches_windows)
    pub(in crate::fixed3d) fn share(self, sum: u32, whole: u32) -> f32 {
        let over = |value: u32| crate::single::narrow(f64::from(value));
        match self {
            Sums::Floored => over(sum.checked_div(whole).absent(Absent::DividedByZero, 0)) / 255.0,
            Sums::Kept => over(sum.saturating_mul(128).checked_div(whole).absent(Absent::DividedByZero, 0)) / 128.0 / 255.0,
        }
    }
}

impl Weighted {
    /// この段の標本と次の段の標本 `next` の、`part` / [`PARTS`] の混ぜの割合。
    ///
    /// # 契約
    /// - 後: 整数の和は重みを掛けて足してから割合にする @test(sake::guests d3d8mip::the_default_host_matches_windows)
    pub(super) fn mixed(self, next: Option<Self>, part: u32, sums: Sums) -> Rgba {
        match (self, next) {
            (Weighted::Whole(near), Some(Weighted::Whole(far))) => {
                let rest = PARTS.saturating_sub(part);
                let ([ar, ag, ab, aa], [br, bg, bb, ba]) = (near, far);
                [(ar, br), (ag, bg), (ab, bb), (aa, ba)].map(|(a, b)| sums.share(a.saturating_mul(rest).saturating_add(b.saturating_mul(part)), WHOLE.saturating_mul(PARTS)))
            }
            (Weighted::Real([ar, ag, ab, aa]), Some(Weighted::Real([br, bg, bb, ba]))) => {
                let part = low_f32(part) / low_f32(PARTS);
                [along(ar, br, part), along(ag, bg, part), along(ab, bb, part), along(aa, ba, part)]
            }
            (Weighted::Whole(near), _) => near.map(|sum| sums.share(sum, WHOLE)),
            (Weighted::Real(near), _) => near,
        }
    }
}
