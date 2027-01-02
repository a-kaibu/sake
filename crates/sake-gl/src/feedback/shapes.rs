//! フィードバックの間の形: つなぎ方と面の向きと切り取りの後の、点・線・三角形の記録 (guest/glfeedback.golden の shape.*・cut.*、Windows 実機)。

use sake_num::{Absent, OrAbsent};

use super::{Feeding, Record, Token};
use crate::enable::Cap;
use crate::format::Format;
use crate::light::Scales;
use crate::names::{PolygonMode, Primitive, Shade};
use crate::shape::camera::Vertex;
use crate::shape::corner::{Corner, Corners, cut, within_planes, within_view, zip};
use crate::shape::grid::Window;
use crate::shape::pieces::{Pieces, Run, pieces};
use crate::shape::polygon::shown;
use crate::shape::smooth::BIAS;
use crate::state::{Groups, unit_coords};

/// 描く先。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Target {
    /// 面の色の形式。
    pub format: Format,
    /// 面の高さ。
    pub height: u32,
}

/// 切った頂点の、値を入れていないテクスチャの座標を書こうとした。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct UnsetCoords;

/// 形 `primitive` の頂点 `vertices` の記録を `feeding` に書く。
///
/// # Errors
///
/// テクスチャを切ったまま座標を書く形で、切り取りが頂点を作ったとき。Windows はそこに値を入れていないメモリを書く。
///
/// # 契約
/// - 後: 点は見える範囲の中の点、線は切って残る部分、多角形は描く面を切って三角形・縁の線・角の点にしたもの @test(sake::guests glfeedback::the_default_host_matches_windows)
pub(crate) fn feed(groups: &Groups, target: Target, primitive: Primitive, vertices: &[Vertex], feeding: &mut Feeding) -> Result<(), UnsetCoords> {
    let textured = groups.unit(0).is_some_and(|own| own.enables.has(Cap::Texture1d) || own.enables.has(Cap::Texture2d));
    let mut fed = Fed { groups, window: Window::new(&groups.viewport, target.height), scales: Scales::drawn(target.format).get(), height: target.height, lost: feeding.layout().has_coords() && !textured, feeding, fresh: true, unset: false };
    pieces(primitive, vertices, &mut fed);
    if fed.unset { Err(UnsetCoords) } else { Ok(()) }
}

/// 記録を書くもの。
struct Fed<'a> {
    groups: &'a Groups,
    window: Window,
    scales: [f32; 4],
    height: u32,
    /// 切り取りの作った頂点の座標が、値を入れていないメモリになるか。
    lost: bool,
    feeding: &'a mut Feeding,
    /// 次の線で、線の模様が初めから始まるか。
    fresh: bool,
    unset: bool,
}

impl Fed<'_> {
    /// 色に掛けて切り取りの前に混ぜる倍率。光の色は、もう倍率で割った値なので掛け直さない。
    const fn palette(&self) -> [f32; 4] {
        if self.groups.enables.has(Cap::Lighting) { [1.0; 4] } else { self.scales }
    }

    /// 0 から 1 に止めて成分の倍率を掛けた色の角。切り取りは、この色で混ぜる。
    fn scaled(&self, corner: &Corner) -> Corner {
        Corner { color: zip(corner.color, self.palette(), |color, scale| color.clamp(0.0, 1.0) * scale), ..*corner }
    }

    /// 倍率を掛けた色の角 `corner` の頂点を書く。
    fn write(&mut self, corner: &Corner) {
        let [_, _, z] = Window::divide(corner.clip);
        let [_, _, _, w] = corner.clip;
        let at = self.window.biased(corner.clip);
        let height = crate::shape::smooth::single(i64::from(self.height));
        let place = [at.x - BIAS, height - (at.y - BIAS), self.window.depth(z), w];
        let color = zip(corner.color, self.palette(), |color, scale| color * scale.recip());
        self.feeding.vertex(&Record { place, color, coords: unit_coords(&corner.coords, 0) });
    }

    /// 切って作った頂点があれば、座標を書けるかを覚える。
    const fn made(&mut self, changed: bool) {
        self.unset |= changed && self.lost;
    }

    /// 線 `ends` を書く。線の模様が初めから始まる線は、別の語になる。
    fn line(&mut self, [from, to]: [Corner; 2]) {
        self.feeding.token(if self.fresh { Token::LineReset } else { Token::Line });
        self.fresh = false;
        self.write(&from);
        self.write(&to);
    }

    fn point(&mut self, corner: &Corner) {
        self.feeding.token(Token::Point);
        self.write(corner);
    }

    fn triangle(&mut self, corners: [Corner; 3]) {
        self.feeding.token(Token::Polygon);
        self.feeding.value(3.0);
        for corner in &corners {
            self.write(corner);
        }
    }

    /// 多角形 `vertices` を書く。平らに塗るときの色は `leading` 番の頂点のもの。`paired` は、切れていない四角形を
    /// 一つ目と三つ目の角で分けること。
    fn area(&mut self, vertices: &[Vertex], leading: usize, paired: bool) {
        let plain: Corners = vertices.iter().map(|vertex| vertex.corner).collect();
        let Some(front) = shown(&self.groups.polygon, self.groups.enables.has(Cap::CullFace), &plain) else { return };
        let mut corners: Corners = vertices.iter().map(|vertex| self.scaled(&if front { vertex.corner } else { Corner { color: vertex.back.absent(Absent::Unset, vertex.corner.color), ..vertex.corner } })).collect();
        if self.groups.shade == Shade::Flat
            && let Some(color) = corners.get(leading).map(|corner| corner.color)
        {
            corners.iter_mut().for_each(|corner| corner.color = color);
        }
        let seen = cut(&corners);
        self.made(seen.changed);
        let [front_mode, back_mode] = self.groups.polygon.modes;
        match if front { front_mode } else { back_mode } {
            PolygonMode::Fill => self.fill(&seen.corners, paired && !seen.changed),
            PolygonMode::Line => self.outline(&seen.corners),
            PolygonMode::Point => {
                for corner in seen.corners.iter().filter(|corner| corner.edge) {
                    self.point(corner);
                }
            }
        }
    }

    /// 切った後の角 `corners` を、三角形にして書く。
    fn fill(&mut self, corners: &[Corner], paired: bool) {
        if paired && let [a, b, c, d] = corners {
            self.triangle([*a, *b, *c]);
            self.triangle([*c, *d, *a]);
            return;
        }
        let Some((first, rest)) = corners.split_first() else { return };
        for [second, third] in rest.array_windows::<2>() {
            self.triangle([*first, *second, *third]);
        }
    }

    /// 切った後の角 `corners` の、縁の印のある辺を書く。
    fn outline(&mut self, corners: &[Corner]) {
        self.fresh = true;
        for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            if from.edge {
                self.line([*from, *to]);
            }
        }
    }
}

impl Pieces for Fed<'_> {
    fn on_point(&mut self, vertex: &Vertex) {
        if vertex.corner.seen() {
            let corner = self.scaled(&vertex.corner);
            self.point(&corner);
        }
    }

    fn on_line(&mut self, ends: [Corner; 2], run: Run) {
        if run != Run::Next {
            self.fresh = true;
        }
        let mut ends = ends.map(|corner| self.scaled(&corner));
        if self.groups.shade == Shade::Flat {
            let [from, to] = &mut ends;
            from.color = to.color;
        }
        if let Some(seen) = within_planes(ends).and_then(within_view) {
            self.made(seen.iter().zip(&ends).any(|(seen, end)| seen.clip.map(f32::to_bits) != end.clip.map(f32::to_bits)));
            self.line(seen);
        }
    }

    fn on_triangle(&mut self, corners: &[Vertex; 3]) {
        self.area(corners, 2, false);
    }

    fn on_banded(&mut self, corners: &[Vertex; 4]) {
        self.area(corners, 2, true);
    }

    fn on_quad(&mut self, corners: &[Vertex; 4]) {
        self.area(corners, 3, true);
    }

    fn on_polygon(&mut self, corners: &[Vertex]) {
        self.area(corners, 0, false);
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_geom::Size;

    use super::{Target, feed};
    use crate::feedback::{Feeding, Layout};
    use crate::format::Number;
    use crate::names::Primitive;
    use crate::shape::camera::Vertex;
        use crate::state::Groups;

    proptest! {
        /// 見える範囲の中の点は一つずつ書かれ、窓の座標は面の中。座標を書く形で点を切っても、座標の誤りは無い。
        #[test]
        fn points_are_written_where_they_remain(ends in proptest::array::uniform3(proptest::array::uniform2(-3.0f32..3.0))) {
            let format = Number::new(1).unwrap().format();
            let groups = Groups::new(format, Size { width: 8, height: 8 });
            let mut feeding = Feeding::new(Layout::Textured, 100);
            prop_assert_eq!(feed(&groups, Target { format, height: 8 }, Primitive::Points, &ends.map(Vertex::flat), &mut feeding), Ok(()));
            let words: Vec<f32> = feeding.finish().words.into_iter().map(f32::from_bits).collect();
            let inside = ends.into_iter().filter(|[x, y]| x.abs() <= 1.0 && y.abs() <= 1.0).count();
            prop_assert_eq!(words.len(), inside.saturating_mul(12));
            prop_assert!(words.chunks(12).all(|point| point[0] == 1793.0 && (0.0..8.0).contains(&point[1]) && (0.0..=8.0).contains(&point[2])));
        }
    }
}
