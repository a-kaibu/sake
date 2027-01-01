//! 立方体テクスチャの標本。実機 (guest/d3d11cube.golden):
//! - 面は大きさが最も大きい成分の向きで、同じ大きさなら横、縦、奥の順に選ぶ。面の座標は成分をその大きさで割り、1 を足して半分にする。
//! - 近いテクセルは面の端で止める。線形の標本は 1/256 テクセルへ切り捨て、面の外に一つ出るテクセルは隣の面の縁から読み、
//!   二つとも出る角は、その重みの 1/3 ずつを他の三つに足す。外の座標の扱いは使わない。
//! - 線形の一つの段は、1 を全てとする単精度の四つのテクセルと重みの積を順に足し、255 を掛けて 128 倍して偶数丸めする。段の間はその整数を
//!   混ぜる。縮めるときと広げるときに近いテクセルを取り段だけを混ぜるなら、単精度のまま混ぜる。
//! - 暗黙の段は、組の三つの画素の向きの差を、画素ごとの面の座標の差に直した長さから決める。

use super::*;
use super::mixing::toward;

/// 面の番号。+X、-X、+Y、-Y、+Z、-Z の順。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::shading) enum Face {
    /// +X。
    Right,
    /// -X。
    Left,
    /// +Y。
    Up,
    /// -Y。
    Down,
    /// +Z。
    Front,
    /// -Z。
    Back,
}

impl Face {
    /// 向き `[x, y, z]` が当たる面。
    ///
    /// # 契約
    /// - 後: 大きさが最も大きい成分の面。同じ大きさは横、縦、奥の順 @test(faces_and_their_coordinates_agree) @test(sake::guests d3d11cube::the_default_host_matches_windows)
    pub(in crate::shading) fn of([x, y, z]: [f32; 3]) -> Self {
        let [ax, ay, az] = [x, y, z].map(f32::abs);
        if ax >= ay && ax >= az {
            if x.is_sign_negative() { Face::Left } else { Face::Right }
        } else if ay >= az {
            if y.is_sign_negative() { Face::Down } else { Face::Up }
        } else if z.is_sign_negative() {
            Face::Back
        } else {
            Face::Front
        }
    }

    /// 向きを、面の横、縦、法線の成分にする。法線の成分は面の外へ向かう向きが正。
    ///
    /// # 契約
    /// - 後: D3D の面の向きの表 @test(faces_and_their_coordinates_agree)
    pub(in crate::shading) const fn turned(self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        match self {
            Face::Right => [-z, -y, x],
            Face::Left => [z, -y, -x],
            Face::Up => [x, z, y],
            Face::Down => [x, -z, -y],
            Face::Front => [x, -y, z],
            Face::Back => [-x, -y, -z],
        }
    }

    /// 面の番号。
    ///
    /// # 契約
    /// - 後: 0 から 5 @test(faces_and_their_coordinates_agree)
    pub(in crate::shading) const fn index(self) -> usize {
        match self {
            Face::Right => 0,
            Face::Left => 1,
            Face::Up => 2,
            Face::Down => 3,
            Face::Front => 4,
            Face::Back => 5,
        }
    }

    /// 向き `toward` の面の座標 (0 から 1)。
    ///
    /// # 契約
    /// - 後: 面の横と縦の成分を法線の成分の大きさで割り、1 を足して半分にした値 @test(faces_and_their_coordinates_agree)
    pub(in crate::shading) fn project(self, toward: [f32; 3]) -> [f32; 2] {
        let [across, down, out] = self.turned(toward);
        let size = out.abs();
        [f32::midpoint(across / size, 1.0), f32::midpoint(down / size, 1.0)]
    }
}

/// 暗黙の段。`edge` は 0 番の段の面の一辺。
///
/// # 契約
/// - 後: 組の上の二画素の差と左の二画素の差の向きを、画素の面の座標の差 (テクセルの単位) に直した長い方から [`math::level`] で決めた段 @test(sake::guests d3d11cube::the_default_host_matches_windows)
pub(super) fn slopes(at: &Register, edge: f32) -> [f32; super::super::run::LANES] {
    let [u, v, w, _] = at;
    let toward = |lane: usize| [u, v, w].map(|part| f32::from_bits(part.get(lane).copied().absent(Absent::PastEnd, 0)));
    let half = edge * 0.5;
    let mut made = [0.0; super::super::run::LANES];
    for left in (0..ACROSS).step_by(2) {
        let (right, below) = (left.saturating_add(1), left.saturating_add(ACROSS));
        let start = toward(left);
        let steps = [right, below].map(|to| {
            let mut change = toward(to);
            for (change, from) in change.iter_mut().zip(start) {
                *change -= from;
            }
            change
        });
        for lane in [left, right, below, below.saturating_add(1)] {
            if let Some(made) = made.get_mut(lane) {
                *made = stepped(toward(lane), steps, half);
            }
        }
    }
    made
}

/// 向き `direction` の画素の、横と縦の向きの差 `steps` からの段。`half` は面の一辺の半分。
///
/// # 契約
/// - 後: 差を画素の面の座標の差 (テクセルの単位) に直した長い方から [`math::level`] で決めた段 @test(sake::guests d3d11cube::the_default_host_matches_windows)
pub(super) fn stepped(direction: [f32; 3], steps: [[f32; 3]; 2], half: f32) -> f32 {
    let face = Face::of(direction);
    let [across, down, out] = face.turned(direction);
    let size = out.abs();
    let squared = |change: [f32; 3]| {
        let [change_across, change_down, change_out] = face.turned(change);
        let mut length = 0.0;
        for (part, moved) in [(across, change_across), (down, change_down)] {
            let step = (moved - part / size * change_out) / size * half;
            length += step * step;
        }
        length
    };
    let [sideways, downward] = steps;
    math::level(squared(sideways).max(squared(downward)))
}

/// 面の外に出たテクセルの、隣の面と座標。`column`・`row` のどちらか一つだけが外にあること。
///
/// # 契約
/// - 後: 出た向きの面の、縁の一列の中のテクセル @test(crossed_texels_stay_inside)
fn across_edge(face: Face, column: i32, row: i32, edge: i32) -> (Face, i32, i32) {
    // 面の一辺を `edge` 倍した座標で、テクセルの中心は奇数。外へ出る成分は面の端 (±edge)、法線は一つ内側。
    let centre = |index: i32| index.saturating_mul(2).saturating_add(1).saturating_sub(edge);
    let outer = |index: i32| if index < 0 { edge.wrapping_neg() } else { edge };
    let outside = |index: i32| index < 0 || index >= edge;
    let across = if outside(column) { outer(column) } else { centre(column) };
    let down = if outside(row) { outer(row) } else { centre(row) };
    let out = edge.saturating_sub(1);
    let minus = i32::wrapping_neg;
    let [x, y, z] = match face {
        Face::Right => [out, minus(down), minus(across)],
        Face::Left => [minus(out), minus(down), across],
        Face::Up => [across, out, down],
        Face::Down => [across, minus(out), minus(down)],
        Face::Front => [across, minus(down), out],
        Face::Back => [minus(across), minus(down), minus(out)],
    };
    let next = if x.abs() == edge {
        if x < 0 { Face::Left } else { Face::Right }
    } else if y.abs() == edge {
        if y < 0 { Face::Down } else { Face::Up }
    } else if z < 0 {
        Face::Back
    } else {
        Face::Front
    };
    let [across, down] = match next {
        Face::Right => [minus(z), minus(y)],
        Face::Left => [z, minus(y)],
        Face::Up => [x, z],
        Face::Down => [x, minus(z)],
        Face::Front => [x, minus(y)],
        Face::Back => [minus(x), minus(y)],
    };
    let index = |part: i32| (part.saturating_add(edge) >> 1).max(0).min(out);
    (next, index(across), index(down))
}

/// 立方体の一番大きい段の、面 `face` の座標 `at` を囲む四つのテクセル。面の外に一つ出るテクセルは隣の面の縁から読む。
///
/// # 契約
/// - 後: 左下、右下、右上、左上の順。二つとも出る角は、面の端で止めたテクセル @test(sake::guests d3d11gather::the_default_host_matches_windows)
pub(super) fn corners(bytes: &[u8], (kind, faces, face): (Octets, &[Vec<Slab>; 6], Face), [s, t]: [f32; 2]) -> [Four<f32>; 4] {
    let level = Level { bytes, faces, kind, level: 0 };
    let edge = i32::from(level.sheet(face).surface.width);
    let size = f32::from(u16::clamped(edge.unsigned_abs()));
    let first = |part: f32| floor((part * size - 0.5) * 256.0) >> 8;
    let (column, row) = (first(s), first(t));
    let outside = |index: i32| index < 0 || index >= edge;
    let inside = |index: i32| index.max(0).min(edge.saturating_sub(1));
    [(0, 1), (1, 1), (1, 0), (0, 0)].map(|(aside, below)| {
        let (column, row) = (column.saturating_add(aside), row.saturating_add(below));
        let texel = match (outside(column), outside(row)) {
            (false, false) => level.texel(face, column, row),
            (true, true) => level.texel(face, inside(column), inside(row)),
            (true, false) | (false, true) => {
                let (next, column, row) = across_edge(face, column, row, edge);
                level.texel(next, column, row)
            }
        };
        texel.map(|part| f32::from(part) / 255.0)
    })
}

/// 一つの段の立方体。
struct Level<'a> {
    /// 資源のバイト。
    bytes: &'a [u8],
    /// 6 面。
    faces: &'a [Vec<Slab>; 6],
    /// テクセルの並び。
    kind: Octets,
    /// 段の番号。
    level: usize,
}

impl Level<'_> {
    /// 面 `face` の段。
    fn sheet(&self, face: Face) -> Sheet<'_> {
        let levels = self.faces.get(face.index()).absent(Absent::PastEnd, &self.faces[0]);
        let surface = levels.get(self.level).or(levels.last()).copied().absent(Absent::PastEnd, Slab { offset: 0, row: 0, width: 1, height: 1 });
        Sheet { bytes: self.bytes, surface }
    }

    /// 面 `face` の面の中のテクセル。
    fn texel(&self, face: Face, column: i32, row: i32) -> [u8; 4] {
        self.sheet(face).octets(self.kind, column.unsigned_abs(), row.unsigned_abs())
    }

    /// 座標 `at` の近いテクセル。
    ///
    /// # 契約
    /// - 後: 面の端で止めたテクセル @test(sake::guests d3d11cube::the_default_host_matches_windows)
    fn nearest(&self, face: Face, [s, t]: [f32; 2]) -> [u8; 4] {
        let edge = i32::from(self.sheet(face).surface.width);
        let index = |part: f32| floor(part * f32::from(u16::clamped(edge.unsigned_abs()))).max(0).min(edge.saturating_sub(1));
        self.texel(face, index(s), index(t))
    }

    /// 座標 `at` の線形の標本の、128 倍した 8 ビットの値。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の整数。0 から 32640 @test(sake::guests d3d11cube::the_default_host_matches_windows)
    fn linear(&self, face: Face, [s, t]: [f32; 2]) -> Four<i32> {
        let edge = i32::from(self.sheet(face).surface.width);
        let size = f32::from(u16::clamped(edge.unsigned_abs()));
        let fine = |part: f32| floor((part * size - 0.5) * 256.0);
        let (x, y) = (fine(s), fine(t));
        let share = |fine: i32| math::from_int(fine & 255) / 256.0;
        let (right, lower) = (share(x), share(y));
        let (left, upper) = (1.0 - right, 1.0 - lower);
        let outside = |index: i32| index < 0 || index >= edge;
        // 足す順の四つのテクセル: 左上、左下、右上、右下。
        let corners = [(0, 0, left * upper), (0, 1, left * lower), (1, 0, right * upper), (1, 1, right * lower)];
        let mut taken: [Option<(f32, [u8; 4])>; 4] = [None; 4];
        let mut spread = 0.0;
        for (slot, (aside, below, weight)) in taken.iter_mut().zip(corners) {
            let (column, row) = ((x >> 8).saturating_add(aside), (y >> 8).saturating_add(below));
            let texel = match (outside(column), outside(row)) {
                (false, false) => self.texel(face, column, row),
                (true, true) => {
                    spread = weight * (1.0 / 3.0);
                    continue;
                }
                (true, false) | (false, true) => {
                    let (next, column, row) = across_edge(face, column, row, edge);
                    self.texel(next, column, row)
                }
            };
            *slot = Some((weight, texel));
        }
        let mut sums = [0.0f32; 4];
        for (weight, texel) in taken.into_iter().flatten() {
            let weight = weight + spread;
            for (sum, part) in sums.iter_mut().zip(texel) {
                *sum += f32::from(part) / 255.0 * weight;
            }
        }
        let [red, green, blue, alpha] = sums;
        let one = |sum: f32| trunc_i32((sum * 255.0 * 128.0).round_ties_even());
        [one(red), one(green), one(blue), one(alpha)]
    }
}

/// 立方体の面 `face` の座標 `at` の、選んだ段の標本。
///
/// # 契約
/// - 後: 冒頭の規則の四つの要素 @test(sake::guests d3d11cube::the_default_host_matches_windows)
pub(super) fn sample(bytes: &[u8], (kind, faces, face): (Octets, &[Vec<Slab>; 6], Face), at: [f32; 2], sampler: &Sampler, chosen: Chosen, cut: bool) -> Four<f32> {
    let level = |level: usize| Level { bytes, faces, kind, level };
    let near = level(chosen.level);
    let next = || level(chosen.level.saturating_add(1));
    if sampler.blends == [false, false, true] {
        let value = |level: Level<'_>| level.nearest(face, at).map(|part| f32::from(part) / 255.0);
        let first = value(near);
        return if chosen.share == 0 { first } else { toward(sampler.reduction, first, value(next()), chosen.share) };
    }
    let blends = sampler.smooth(chosen);
    let value = |level: Level<'_>| if blends { level.linear(face, at) } else { level.nearest(face, at).map(|part| i32::from(part) << 7) };
    let first = value(near);
    let mixed = if chosen.share == 0 { first } else { toward(sampler.reduction, first, value(next()), chosen.share) };
    let [red, green, blue, alpha] = mixed;
    let one = |mixed: i32| share(if cut { mixed >> 7 << 7 } else { mixed });
    [one(red), one(green), one(blue), one(alpha)]
}

#[cfg(test)]
mod tests;
