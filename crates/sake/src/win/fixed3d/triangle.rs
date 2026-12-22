//! 三角形の描画: 向きで選び、切って、値の平面を作る。
//!
//! 節: D3D9.CULL、D3D9.RASTER.CLIP、D3D8.CLIP.START (切る三角形は一番左の頂点から始める。前に切った三角形の頂点は、切り取りの空間の座標のまま比べる)。

use super::clip::{self, Corner};
use super::color::Rgba;
use super::cover::{Cover, places, snap};
use super::draw::Brush;
use super::pixel::Target;
use super::plane::{Near, Places, Slopes};
use super::vertex::{Values, Vertex, View};
use crate::win::geom::Point;

/// 三角形 `corners` を、`key` の一番小さい頂点から始まるように回す。
///
/// # 契約
/// - 後: 並びの向きは変わらない。同じ値なら前の頂点から始める @test(sake::guests d3d8scene::the_default_host_matches_windows) @kani(fixed3d_turns)
#[flux_rs::spec(fn([C; _], F) -> [C; _])]
pub(super) fn turned<C: Copy, K: PartialOrd, F: Fn(&C) -> K>([a, b, c]: [C; 3], key: F) -> [C; 3] {
    let (one, two, three) = (key(&a), key(&b), key(&c));
    if two < one && !(three < two) {
        [b, c, a]
    } else if three < one && three < two {
        [c, a, b]
    } else {
        [a, b, c]
    }
}

/// 画面の三角形 `corners` の、時計回りが正の面積の二倍。
///
/// # 契約
/// - 後: 倍精度の外積 @test(sake::guests d3d8scene::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Vertex; _]) -> f64)]
fn area(corners: &[Vertex; 3]) -> f64 {
    let [[ax, ay], [bx, by], [cx, cy]] = corners.each_ref().map(|vertex| vertex.place.map(f64::from));
    (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
}

impl Brush<'_> {
    /// 三角形を描く。
    ///
    /// # 契約
    /// - 後: 覆う画素が、補間した値の色。平らな塗りなら一つ目の頂点の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target
    #[flux_rs::spec(fn(&Self, &mut Target, &[Vertex; _]))]
    pub(super) fn triangle(&self, target: &mut Target<'_>, corners: &[Vertex; 3]) {
        if !self.pipeline.cull.keeps(area(corners)) {
            return;
        }
        let [first, _, _] = corners;
        let flat = self.pipeline.flat.then(|| first.values.diffuse());
        let [a, b, c] = corners.map(|vertex| vertex.clip.map(|place| Corner { place, values: vertex.values }));
        let Some(((a, b), c)) = a.zip(b).zip(c) else {
            self.placed(target, corners, flat);
            return;
        };
        if ![a, b, c].iter().any(|corner| clip::DEPTHS.iter().any(|side| side.beyond(corner.place) < 0.0)) {
            self.spatial(target, *corners, flat);
            return;
        }
        let polygon: Vec<Vertex> = clip::in_depth(&[a, b, c]).into_iter().map(|corner| Vertex::cornered(corner, &self.pipeline.view, 0.0)).collect();
        for piece in clip::fan(&polygon) {
            self.spatial(target, piece, flat);
        }
    }

    /// 手前と奥の面の間にある、変換する頂点の三角形を描く。
    ///
    /// # 契約
    /// - 後: 画面の外へ出ていれば切った部分を描いた @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target
    #[flux_rs::spec(fn(&Self, &mut Target, [Vertex; _], Option<[f32; _]>))]
    fn spatial(&self, target: &mut Target<'_>, corners: [Vertex; 3], flat: Option<Rgba>) {
        let view = &self.pipeline.view;
        let from = turned(corners, |vertex| vertex.left(view)).map(|vertex| Corner { place: vertex.clip.unwrap_or_default(), values: vertex.values });
        let Some(polygon) = clip::in_space(&from, view) else {
            self.perspective(target, corners, flat);
            return;
        };
        let polygon: Vec<Vertex> = polygon.into_iter().map(|corner| Vertex::cornered(corner, view, -0.5)).collect();
        for piece in clip::fan(&polygon) {
            if self.pipeline.cull.keeps(area(&piece)) {
                self.perspective(target, piece, flat);
            }
        }
    }

    /// 画面の中の、変換する頂点の三角形を描く。
    ///
    /// # 契約
    /// - 後: 切り取りの空間で一番左の頂点から始めた平面の値で描いた @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target
    #[flux_rs::spec(fn(&Self, &mut Target, [Vertex; _], Option<[f32; _]>))]
    fn perspective(&self, target: &mut Target<'_>, corners: [Vertex; 3], flat: Option<Rgba>) {
        let corners = turned(corners, |vertex| vertex.clip.map_or(0.0, |[x, _, _, _]| x));
        let snapped = corners.map(|vertex| snap(vertex.place));
        let places = Places::new(snapped.map(places));
        let weighed = corners.map(|vertex| vertex.values.weighed(vertex.values.rhw()));
        let planes = Values::gathered(weighed.each_ref(), |values| places.zeroed(values));
        self.fill(target, snapped, &Slopes { planes, quad: planes, near: Near::Scaled, flat });
    }

    /// 変換した頂点の三角形を描く。
    ///
    /// # 契約
    /// - 後: 描く先の外へ出ていれば切った部分を描いた @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target
    #[flux_rs::spec(fn(&Self, &mut Target, &[Vertex; _], Option<[f32; _]>))]
    fn placed(&self, target: &mut Target<'_>, corners: &[Vertex; 3], flat: Option<Rgba>) {
        let is_near = corners.iter().any(|vertex| vertex.values.rhw() != 1.0);
        let near = if is_near { Near::Divided } else { Near::Even };
        let View { width, height, .. } = self.pipeline.view;
        let size = [width, height].map(f32::from);
        let corners = turned(*corners, |vertex| vertex.left(&self.pipeline.view))
            .map(|vertex| Corner { place: vertex.place, values: if is_near { vertex.values.weighed(vertex.values.rhw()) } else { vertex.values } });
        let mut paint = |piece: [Corner<[f32; 2]>; 3]| {
            let places = Places::new(piece.map(|corner| corner.place));
            let values = piece.each_ref().map(|corner| &corner.values);
            let surface = Slopes { planes: Values::gathered(values, |values| places.cornered(values)), quad: Values::gathered(values, |values| places.zeroed(values)), near, flat };
            self.fill(target, piece.map(|corner| snap(corner.place)), &surface);
        };
        if clip::fits(&corners.map(|corner| corner.place), size) {
            paint(corners);
        } else {
            for piece in clip::on_screen(&corners, size) {
                paint(piece);
            }
        }
    }

    /// 頂点 `corners` の三角形の、ビューポートの中の画素を描く。
    ///
    /// # 契約
    /// - 後: 覆う画素が値の元 `surface` の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target
    #[flux_rs::spec(fn(&Self, &mut Target, [Point<i32>; _], &Slopes))]
    fn fill(&self, target: &mut Target<'_>, corners: [Point<i32>; 3], surface: &Slopes) {
        let Some(cover) = Cover::new(corners) else { return };
        let [columns, rows] = self.window.clone();
        for row in cover.rows(rows) {
            for column in cover.span(row, columns.clone()) {
                self.dot(target, [column, row], &surface.spot([column, row]));
            }
        }
    }
}
