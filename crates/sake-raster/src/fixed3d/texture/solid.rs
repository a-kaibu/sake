//! 体積テクスチャの標本 (D3D8.VOLUME.LINEAR)。奥の面の選び方と、二つの面の混ぜ。

use sake_mem::guest::host_len;
use sake_num::{Absent, Clamped, OrAbsent as _};
use super::{Address, FINE, Filter, Level, STEPS, Sums, Texture, WHOLE, Weighted, step};
use super::super::aniso::Footprint;
use super::super::clip::along;
use super::super::color::Rgba;
use crate::single::{floor_i32, low_f32};

/// 体積テクスチャの、奥へ並ぶ面。
#[derive(Clone, Debug)]
pub struct Solid<'a> {
    /// 大きい段からの、段ごとの手前からの面。
    pub levels: Vec<Vec<Level<'a>>>,
    /// 奥の外の扱い (D3DTSS_ADDRESSW)。
    pub address: Address,
}

impl Texture<'_> {
    /// 体積の座標 (`u`, `v`, `w`) の標本。`footprint` は画素の足跡、`around` は左上・右・下の画素の座標。
    ///
    /// # 契約
    /// - 後: 奥の面を選ぶか、二つの面を混ぜた標本。小さい段は三つの軸の変化の長さで選ぶ @test(sake::guests d3d8volume::the_default_host_matches_windows)
    pub(in crate::fixed3d) fn sample_solid<F: Fn() -> Footprint, A: Fn() -> [[f32; 3]; 3]>(&self, solid: &Solid<'_>, [u, v, w]: [f64; 3], (footprint, around): (F, A), sums: Sums) -> Rgba {
        let deep = f32::from(u16::clamped(solid.levels.first().map(Vec::len).absent_default(Absent::PastEnd)));
        let longest = || {
            let [[_, _, first], [_, _, right], [_, _, down]] = around();
            footprint().longest_deep([self.level.width, self.level.height].map(f32::from), [(right - first) * deep, (down - first) * deep])
        };
        // 奥の外の面は、どのテクセルも縁の色。
        let outside = Level::default();
        let read = |filter: Filter, at: usize| {
            let slices = solid.levels.get(at).or_else(|| solid.levels.first()).map(Vec::as_slice).absent_default(Absent::PastEnd);
            let depth = slices.len();
            let place = w * f64::from(u32::clamped(depth));
            let slice = |index: i32| solid.address.index(index, i32::clamped(depth)).and_then(|index| slices.get(host_len(index.unsigned_abs()))).absent(Absent::PastEnd, &outside);
            match filter {
                Filter::Point => self.nearest(slice(floor_i32((place * 64.0).round() / 64.0)), [u, v]),
                Filter::Linear | Filter::Anisotropic(_) => {
                    let (front, far) = step(place, self.subtexel);
                    let is_real = !self.format.sums_whole() || self.address.contains(&Address::Border) || solid.address == Address::Border;
                    self.trilinear([slice(front), slice(front.saturating_add(1))], [u, v], (far, is_real))
                }
            }
        };
        self.mipped(longest, read, sums)
    }

    /// 手前と奥の面 `slices` の座標 (`u`, `v`) の、隣り合う八つのテクセルの混ぜ。`far` は奥の面の割合 ([`STEPS`] が全て) (D3D8.VOLUME.LINEAR)。
    ///
    /// # 契約
    /// - 後: 奥、縦、横の順に混ぜる。整数で和を作らない形式か縁の色を読むことがあれば単精度、他は 1/128 の刻みの整数で、混ぜるたびに切り捨てる @test(sake::guests d3d8volume::the_default_host_matches_windows)
    fn trilinear(&self, slices: [&Level<'_>; 2], [u, v]: [f64; 2], (far, is_real): (i32, bool)) -> Weighted {
        let [front, back] = slices;
        let ((left, right_part), (top, below_part)) = (step(u * f64::from(front.width.max(back.width)), self.subtexel), step(v * f64::from(front.height.max(back.height)), self.subtexel));
        let (right, bottom) = (left.saturating_add(1), top.saturating_add(1));
        // 手前の四つ、奥の四つの順で、それぞれ左上・右上・左下・右下。
        let corners = [(front, left, top), (front, right, top), (front, left, bottom), (front, right, bottom), (back, left, top), (back, right, top), (back, left, bottom), (back, right, bottom)];
        let parts = [right_part, below_part, far].map(i32::unsigned_abs);
        if is_real {
            let [x, y, z] = parts.map(|part| low_f32(part) / low_f32(STEPS.unsigned_abs()));
            let texels = corners.map(|(level, column, row)| self.real(level, column, row));
            return Weighted::Real(std::array::from_fn(|lane| {
                let of = |texel: Rgba| {
                    let [r, g, b, a] = texel;
                    [r, g, b, a].get(lane).copied().absent_default(Absent::PastEnd)
                };
                let [a, b, c, d, e, f, g, h] = texels.map(of);
                along(along(along(a, e, z), along(c, g, z), y), along(along(b, f, z), along(d, h, z), y), x)
            }));
        }
        let [x, y, z] = parts;
        let mix = |near: u32, next: u32, part: u32| near.saturating_mul(STEPS.unsigned_abs().saturating_sub(part)).saturating_add(next.saturating_mul(part)) .checked_div(STEPS.unsigned_abs()).absent(Absent::DividedByZero, 0);
        let texels = corners.map(|(level, column, row)| self.whole(level, column, row));
        Weighted::Whole(std::array::from_fn(|lane| {
            let of = |texel: Rgba<u8>| {
                let [r, g, b, a] = texel;
                u32::from([r, g, b, a].get(lane).copied().absent_default(Absent::PastEnd)).saturating_mul(FINE)
            };
            let [a, b, c, d, e, f, g, h] = texels.map(of);
            mix(mix(mix(a, e, z), mix(c, g, z), y), mix(mix(b, f, z), mix(d, h, z), y), x).saturating_mul(WHOLE / FINE)
        }))
    }
}
