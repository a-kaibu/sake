//! 一番大きい段の隣り合う四つのテクセルを読む (gather4)。実機 (guest/d3d11gather.golden):
//! - 四つは線形の標本と同じ位置 (テクセルの単位から 0.5 を引いて 1/256 へ切り捨てた床) の、左下、右下、右上、左上の順。
//! - 取り方の混ぜ方と段の値は使わない。外の座標の扱いはテクセルごとに掛かる。

use super::*;
use super::cube::{Level, across_edge};
use crate::shading::run::{LANES, Pick};

/// 四つのテクセルの、左上からの列と行。
const ORDER: [(i32, i32); PARTS] = [(0, 1), (1, 1), (1, 0), (0, 0)];

impl Texture {
    /// 座標 `at` を囲む四つのテクセルの、`pick` の要素。
    ///
    /// # 契約
    /// - 後: 左下、右下、右上、左上の順。比べる読みは 0 か 1。面が無ければ 0 @test(sake::guests d3d11gather::the_default_host_matches_windows)
    pub(in crate::shading) fn gather(&self, bytes: &[u8], sampler: &Sampler, at: &Register, pick: &Pick) -> Register {
        let mut made = [NONE; PARTS];
        let [u, v, w, _] = at;
        for lane in 0..LANES {
            let part = |from: &Lane| f32::from_bits(from.get(lane).copied().absent(Absent::PastEnd, 0));
            let (stack, place) = self.surfaces.spot([part(u), part(v), part(w)]);
            let [across, down] = pick.shift.map(|shift| shift.get(lane).copied().absent(Absent::PastEnd, 0));
            let texels = match stack {
                Stack::Flat(levels) => levels.first().map(|surface| self.flat(sampler, Sheet { bytes, surface: *surface }, place, (across, down))),
                Stack::Cube(kind, faces, face) => Some(corners(bytes, (kind, faces, face), place)),
                Stack::Deep(..) => None,
            };
            let Some(texels) = texels else { continue };
            let reference = pick.reference.and_then(|reference| reference.get(lane).copied()).map(f32::from_bits);
            for (to, texel) in made.iter_mut().zip(texels) {
                let value = texel.get(pick.channel).copied().absent(Absent::PastEnd, 0.0);
                let value = match (sampler.reduction, reference) {
                    (Reduction::Compare(compare), Some(reference)) => f32::from(u8::from(compare.holds(self.bounded(reference), value))),
                    _ => value,
                };
                if let Some(to) = to.get_mut(lane) {
                    *to = value.to_bits();
                }
            }
        }
        made
    }

    /// 2D の面の座標 `at` を囲む四つのテクセル。
    fn flat(&self, sampler: &Sampler, sheet: Sheet<'_>, [u, v]: [f32; 2], (over, under): (i32, i32)) -> [Four<f32>; PARTS] {
        let Slab { width, height, .. } = sheet.surface;
        let [sideways, downward, _] = sampler.reach;
        let first = |part: f32, size: u16| floor((part * f32::from(size) - 0.5) * 256.0) >> 8;
        let (column, row) = (first(u, width).saturating_add(over), first(v, height).saturating_add(under));
        let edge = wide::filled(self.texels.present(), sampler.border);
        let texel = |(aside, below): (i32, i32)| {
            let found = sheet::place(sideways.index(column.saturating_add(aside), width), downward.index(row.saturating_add(below), height));
            found.map(|(x, y)| self.channels(&sheet, x, y)).absent(Absent::Omitted, edge)
        };
        // 画素ごとに走るので、配列の `map` を使わず書き下す。
        let [first, second, third, fourth] = ORDER;
        [texel(first), texel(second), texel(third), texel(fourth)]
    }
}

/// 立方体の一番大きい段の、面 `face` の座標 `at` を囲む四つのテクセル。面の外に一つ出るテクセルは隣の面の縁から読む。
///
/// # 契約
/// - 後: 左下、右下、右上、左上の順。二つとも出る角は、面の端で止めたテクセル @test(sake::guests d3d11gather::the_default_host_matches_windows)
fn corners(bytes: &[u8], (kind, faces, face): (Octets, &[Vec<Slab>; 6], Face), [s, t]: [f32; 2]) -> [Four<f32>; 4] {
    let level = Level { bytes, faces, kind, level: 0 };
    let edge = i32::from(level.sheet(face).surface.width);
    let size = f32::from(u16::clamped(edge.unsigned_abs()));
    let first = |part: f32| floor((part * size - 0.5) * 256.0) >> 8;
    let (column, row) = (first(s), first(t));
    let outside = |index: i32| index < 0 || index >= edge;
    let inside = |index: i32| index.max(0).min(edge.saturating_sub(1));
    let around = |(aside, below): (i32, i32)| {
        let (column, row) = (column.saturating_add(aside), row.saturating_add(below));
        let texel = match (outside(column), outside(row)) {
            (false, false) => level.texel(face, column, row),
            (true, true) => level.texel(face, inside(column), inside(row)),
            (true, false) | (false, true) => {
                let (next, column, row) = across_edge(face, column, row, edge);
                level.texel(next, column, row)
            }
        };
        let [red, green, blue, alpha] = texel;
        [f32::from(red) / 255.0, f32::from(green) / 255.0, f32::from(blue) / 255.0, f32::from(alpha) / 255.0]
    };
    let [first, second, third, fourth] = ORDER;
    [around(first), around(second), around(third), around(fourth)]
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Contents, Surfaces, Texels, Texture, Wide};

    proptest! {
        #[test]
        fn only_unorm_depths_bound_the_reference(reference in -4.0f32..4.0, unorm in any::<bool>()) {
            let texels = Texels::Wide(if unorm { Wide::Word1 } else { Wide::Single1 });
            let texture = Texture { memory: Contents::default(), texels, surfaces: Surfaces::Layers(Vec::new()), truncates: false, line: false };
            let wanted = if unorm { reference.clamp(0.0, 1.0) } else { reference };
            prop_assert_eq!(texture.bounded(reference).to_bits(), wanted.to_bits());
        }
    }
}
