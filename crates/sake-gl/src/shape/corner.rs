//! 頂点と、切り取り (glClipPlane と見える範囲の六つの面。kikizake の opengl の clip-*・clip-nc-*・persp-*、Windows 実機)。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use crate::enable::{Cap, Enables};

/// 切り取る面の数 (GL_MAX_CLIP_PLANES)。
const PLANES: usize = 6;

/// 切り取る面の入り切り。
const CAPS: [Cap; PLANES] = [Cap::ClipPlane0, Cap::ClipPlane1, Cap::ClipPlane2, Cap::ClipPlane3, Cap::ClipPlane4, Cap::ClipPlane5];

/// 描く形の頂点。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Corner {
    /// 切り取りの座標。
    #[save(1)]
    pub clip: [f32; 4],
    /// 色 (番号の形式では初めの値が番号)。
    #[save(2)]
    pub color: [f32; 4],
    /// 目の座標の奥行き。
    #[save(3)]
    pub eye: f32,
    /// 霧に残る色の割合 (霧が無ければ 1)。
    #[save(7, absent = 1.0)]
    pub fog: f32,
    /// 行列を掛けたテクスチャの座標。
    #[save(6, absent = [0.0, 0.0, 0.0, 1.0])]
    pub coords: [f32; 4],
    /// 入っている切り取る面の、内側への長さ (切れている面は 0)。
    #[save(4)]
    pub inner: [f32; PLANES],
    /// ここから次の頂点への辺が、多角形の縁か。
    #[save(5)]
    pub edge: bool,
    /// 単位 1 の、行列を掛けたテクスチャの座標。
    #[save(8, absent = [0.0, 0.0, 0.0, 1.0])]
    pub second: [f32; 4],
}

impl Corner {
    /// 切り取りの座標の割る数で割った、テクスチャの横・縦・割る数。
    ///
    /// # 契約
    /// - 後: 逆数を掛けた値 @test(sake-gl texture::cloth::tests::cloths_dress_their_fragments)
    #[must_use]
    pub(crate) const fn woven(&self) -> [f32; 3] {
        let ([s, t, _, q], [_, _, _, w]) = (self.coords, self.clip);
        let inverse = 1.0 / w;
        [s * inverse, t * inverse, q * inverse]
    }

    /// 切り取りの座標の割る数で割った、単位 1 のテクスチャの横・縦・割る数。
    ///
    /// # 契約
    /// - 後: 逆数を掛けた値 @test(sake-gl texture::cloth::tests::a_second_cloth_goes_over_the_first)
    #[must_use]
    pub(crate) const fn woven_second(&self) -> [f32; 3] {
        let ([s, t, _, q], [_, _, _, w]) = (self.second, self.clip);
        let inverse = 1.0 / w;
        [s * inverse, t * inverse, q * inverse]
    }

    /// 見える範囲と、切り取る面の内側か。
    ///
    /// # 契約
    /// - 後: どの面の上も内側 @test(planes_cut_polygons_and_lines)
    #[must_use]
    pub fn seen(&self) -> bool {
        VIEW.iter().chain(&OWN).all(|wall| wall.inside(self) >= 0.0)
    }

    /// 内側の頂点 `self` から外側の頂点 `outside` へ、割合 `t` だけ進んだ頂点。
    ///
    /// # 契約
    /// - 後: 全ての値が、単精度の `内 + t * (外 - 内)`。縁の印は `self` のもの @test(polygons_are_cut_by_the_view)
    #[must_use]
    fn toward(&self, outside: &Corner, t: f32) -> Corner {
        let mix = |inside: f32, outside: f32| inside + t * (outside - inside);
        Corner { clip: zip(self.clip, outside.clip, mix), color: zip(self.color, outside.color, mix), eye: mix(self.eye, outside.eye), fog: mix(self.fog, outside.fog), coords: zip(self.coords, outside.coords, mix), second: zip(self.second, outside.second, mix), inner: zip6(self.inner, outside.inner, mix), edge: self.edge }
    }
}

/// 四つの値の組 `a` と `b` を、一つずつ `join` で合わせる。
///
/// # 契約
/// - 後: 同じ場所の二つの値の `join` の答え @test(polygons_are_cut_by_the_view)
#[must_use]
pub fn zip([a, b, c, d]: [f32; 4], [e, f, g, h]: [f32; 4], join: impl Fn(f32, f32) -> f32) -> [f32; 4] {
    [join(a, e), join(b, f), join(c, g), join(d, h)]
}

/// 切り取る面ごとの値の組 `a` と `b` を、一つずつ `join` で合わせる。
///
/// # 契約
/// - 後: 同じ場所の二つの値の `join` の答え @test(planes_cut_polygons_and_lines)
fn zip6([a, b, c, d, e, f]: [f32; PLANES], [g, h, i, j, k, l]: [f32; PLANES], join: impl Fn(f32, f32) -> f32) -> [f32; PLANES] {
    [join(a, g), join(b, h), join(c, i), join(d, j), join(e, k), join(f, l)]
}

/// 目の座標 `eye` の、切り取る面 `planes` の内側への長さ。
///
/// # 契約
/// - 後: 入っている面は式の値、切れている面は 0 @test(planes_cut_polygons_and_lines)
#[must_use]
pub fn inner(enables: Enables, planes: &[[f32; 4]; PLANES], [x, y, z, w]: [f32; 4]) -> [f32; PLANES] {
    let mut inner = [0.0; PLANES];
    for ((inner, cap), [a, b, c, d]) in inner.iter_mut().zip(CAPS).zip(planes) {
        if enables.has(cap) {
            *inner = a * x + b * y + c * z + d * w;
        }
    }
    inner
}

/// 頂点を切る面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wall {
    /// 見える範囲の、切り取りの座標の軸の、負の側。
    Low(Axis),
    /// 見える範囲の、切り取りの座標の軸の、正の側。
    High(Axis),
    /// glClipPlane の面。
    Plane(usize),
}

/// 切り取りの座標の軸。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Axis {
    /// 横。
    X,
    /// 縦。
    Y,
    /// 奥行き。
    Z,
}

/// 見える範囲の面。切る順。
const VIEW: [Wall; 6] = [Wall::Low(Axis::X), Wall::High(Axis::X), Wall::Low(Axis::Y), Wall::High(Axis::Y), Wall::Low(Axis::Z), Wall::High(Axis::Z)];

/// glClipPlane の面。切る順。
const OWN: [Wall; PLANES] = [Wall::Plane(0), Wall::Plane(1), Wall::Plane(2), Wall::Plane(3), Wall::Plane(4), Wall::Plane(5)];

impl Wall {
    /// 頂点 `corner` の、内側への長さ。
    ///
    /// # 契約
    /// - 後: 0 以上なら内側 @test(polygons_are_cut_by_the_view)
    fn inside(self, corner: &Corner) -> f32 {
        let [x, y, z, w] = corner.clip;
        let along = |axis: Axis| match axis {
            Axis::X => x,
            Axis::Y => y,
            Axis::Z => z,
        };
        match self {
            Wall::Low(axis) => w + along(axis),
            Wall::High(axis) => w - along(axis),
            Wall::Plane(plane) => corner.inner.get(plane).copied().absent(Absent::PastEnd, 0.0),
        }
    }
}

/// 切った多角形。
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    /// 残った頂点。
    pub corners: Vec<Corner>,
    /// 縁が、見える範囲の一つの面を横切った数の、最も大きいもの (凹んだ多角形だけが 2 を超える)。
    pub crossings: usize,
    /// 頂点が変わったか。
    pub changed: bool,
}

/// 多角形 `corners` を、見える範囲と glClipPlane の面で切る。
///
/// # 契約
/// - 後: 面ごとに、前の頂点からの辺が横切る点と、内側の頂点を順に並べたもの。切った辺の縁の印は、出る所では真、入る所では元の辺のもの @test(polygons_are_cut_by_the_view) @test(planes_cut_polygons_and_lines)
#[must_use]
pub(crate) fn cut(corners: &[Corner]) -> Cut {
    let mut all = Cut { corners: corners.to_vec(), crossings: 0, changed: false };
    for wall in VIEW {
        let crossed = all.by(wall);
        all.crossings = all.crossings.max(crossed);
    }
    for wall in OWN {
        all.by(wall);
    }
    all
}

impl Cut {
    /// 面 `wall` で切り、縁の横切った数を返す。
    ///
    /// # 契約
    /// - 後: 内側の部分だけが残る @test(polygons_are_cut_by_the_view)
    #[flux_rs::spec(fn(&mut Self, Wall) -> usize)]
    fn by(&mut self, wall: Wall) -> usize {
        if self.corners.iter().all(|corner| wall.inside(corner) >= 0.0) {
            return 0;
        }
        self.changed = true;
        let held = core::mem::take(&mut self.corners);
        let mut crossed = 0usize;
        for (from, to) in held.last().into_iter().chain(&held).zip(&held) {
            let (before, after) = (wall.inside(from), wall.inside(to));
            if (before >= 0.0) != (after >= 0.0) {
                crossed = crossed.saturating_add(1);
                self.corners.push(if before >= 0.0 { Corner { edge: true, ..from.toward(to, before / (before - after)) } } else { Corner { edge: from.edge, ..to.toward(from, after / (after - before)) } });
            }
            if after >= 0.0 {
                self.corners.push(*to);
            }
        }
        crossed
    }
}

/// 線分 `ends` を、面 `walls` で切る。
///
/// # 契約
/// - 拒む: 一つの面の外に両端があれば `None`
/// - 後: 内側の部分の両端 @test(planes_cut_polygons_and_lines)
fn trimmed(mut ends: [Corner; 2], walls: &[Wall]) -> Option<[Corner; 2]> {
    for wall in walls {
        let [a, b] = ends;
        let [before, after] = [wall.inside(&a), wall.inside(&b)];
        match (before >= 0.0, after >= 0.0) {
            (true, true) => {}
            (false, false) => return None,
            (true, false) => ends = [a, a.toward(&b, before / (before - after))],
            (false, true) => ends = [b.toward(&a, after / (after - before)), b],
        }
    }
    Some(ends)
}

/// 線分 `ends` を、glClipPlane の面で切る。
///
/// # 契約
/// - 拒む: 一つの面の外に両端があれば `None`
/// - 後: 内側の部分の両端 @test(planes_cut_polygons_and_lines)
#[must_use]
pub fn within_planes(ends: [Corner; 2]) -> Option<[Corner; 2]> {
    trimmed(ends, &OWN)
}

/// 線分 `ends` を、見える範囲で切る。
///
/// # 契約
/// - 拒む: 一つの面の外に両端があれば `None`
/// - 後: 内側の部分の両端 @test(planes_cut_polygons_and_lines)
#[must_use]
pub fn within_view(ends: [Corner; 2]) -> Option<[Corner; 2]> {
    trimmed(ends, &VIEW)
}

/// 多角形 `corners` の、w で割った座標での符号付きの面積の 2 倍。
///
/// # 契約
/// - 後: 左回りなら正 @test(areas_tell_the_turn)
#[must_use]
pub fn area(corners: &[Corner]) -> f64 {
    let flat = |corner: &Corner| {
        let [x, y, _, w] = corner.clip;
        let inverse = 1.0 / w;
        [f64::from(x * inverse), f64::from(y * inverse)]
    };
    corners.iter().zip(corners.iter().cycle().skip(1)).map(|(from, to)| (flat(from), flat(to))).map(|([a, b], [c, d])| a * d - c * b).sum()
}

#[cfg(test)]
mod tests {
    use super::{Corner, area, cut, inner, within_planes, within_view};
    use crate::enable::{Cap, Enables};

    fn at(x: f32, y: f32) -> Corner {
        Corner { clip: [x, y, 0.0, 1.0], color: [x; 4], eye: 0.0, fog: 1.0, coords: [0.0; 4], inner: [0.0; 6], edge: false, second: [0.0, 0.0, 0.0, 1.0] }
    }

    #[test]
    fn polygons_are_cut_by_the_view() {
        let whole = [at(-0.5, -0.5), at(0.5, -0.5), at(0.0, 0.5)];
        let same = cut(&whole);
        assert_eq!((same.corners, same.crossings, same.changed), (whole.to_vec(), 0, false));
        let some = cut(&[at(0.0, 0.0), at(2.0, 0.0), at(0.0, 0.5)]);
        assert_eq!(some.corners.iter().map(|corner| (corner.clip[0], corner.clip[1], corner.color[0], corner.edge)).collect::<Vec<_>>(), [(0.0, 0.0, 0.0, false), (1.0, 0.0, 1.0, true), (1.0, 0.25, 1.0, false), (0.0, 0.5, 0.0, false)]);
        assert_eq!((some.crossings, some.changed), (2, true));
        assert!(cut(&[at(2.0, 0.0), at(3.0, 0.0), at(2.0, 1.0)]).corners.is_empty());
        // 凹んだ多角形は、一つの面を四度横切る。
        assert_eq!(cut(&[at(0.0, -0.5), at(2.0, -0.5), at(0.5, 0.0), at(2.0, 0.5), at(0.0, 0.5)]).crossings, 4);
    }

    #[test]
    fn planes_cut_polygons_and_lines() {
        let mut enables = Enables::default();
        enables.switch(Cap::ClipPlane2, true);
        let planes = [[1.0, 0.0, 0.0, 0.0]; 6];
        assert_eq!(inner(enables, &planes, [-0.5, 0.0, 0.0, 1.0]), [0.0, 0.0, -0.5, 0.0, 0.0, 0.0]);
        let own = |x: f32, y: f32| Corner { inner: inner(enables, &planes, [x, y, 0.0, 1.0]), ..at(x, y) };
        assert_eq!([own(0.5, 1.0), own(-0.5, 0.0), own(0.5, 1.1)].map(|corner| corner.seen()), [true, false, false]);
        assert_eq!(cut(&[own(-0.5, 0.0), own(0.5, 0.0), own(0.5, 0.5)]).corners.len(), 4);
        let [a, b] = within_planes([own(-0.5, 0.0), own(1.5, 0.0)]).unwrap();
        assert_eq!((a.clip[0], b.clip[0]), (0.0, 1.5));
        assert_eq!(within_view([a, b]).unwrap()[1].clip[0], 1.0);
        assert_eq!((within_planes([own(-0.5, 0.0), own(-0.1, 0.0)]), within_view([own(1.5, 0.0), own(1.1, 0.0)])), (None, None));
    }

    #[test]
    fn areas_tell_the_turn() {
        assert_eq!(area(&[at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0)]), 1.0);
        assert_eq!(area(&[at(0.0, 1.0), at(1.0, 0.0), at(0.0, 0.0)]), -1.0);
    }
}
