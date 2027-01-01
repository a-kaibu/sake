//! 三角形の描画: 向きで選び、切って、値の平面を作る。
//!
//! 節: D3D9.CULL、D3D9.RASTER.CLIP、D3D8.CLIP.START (切る三角形は一番左の頂点から始める。前に切った三角形の頂点は、切り取りの空間の座標のまま比べる)。

use super::generation::Generation;
use sake_num::{Absent, OrAbsent as _};

use super::clip::{self, Corner, Side};
use super::color::Rgba;
use super::cover::{Cover, places, snap};
use super::draw::{Brush, Fill};
use super::pixel::Target;
use super::plane::{Near, Places, Slopes};
use super::segment::Segment;
use super::vertex::{Values, Vertex, View};
use crate::geom::Point;

/// 切らずに描く三角形の、頂点の位置の大きさの限り (画素)。
const GUARD: f32 = 8192.0;

/// 三角形 `corners` を、`key` の一番小さい頂点から始まるように回す。
///
/// # 契約
/// - 後: 並びの向きは変わらない。同じ値なら前の頂点から始める @test(sake::guests d3d8scene::the_default_host_matches_windows) @kani(fixed3d_turns)
pub(super) fn turned<C: Copy, K: PartialOrd, F: Fn(&C) -> K>([a, b, c]: [C; 3], key: F) -> [C; 3] {
    let (one, two, three) = (key(&a), key(&b), key(&c));
    if two < one && two <= three {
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
fn area(corners: &[Vertex; 3]) -> f64 {
    let [[ax, ay], [bx, by], [cx, cy]] = corners.each_ref().map(|vertex| vertex.place.map(f64::from));
    (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
}

/// 切った多角形 `polygon` の三角形。
///
/// # 契約
/// - 後: 扇の三角形。多角形の中の辺は、切る前の辺ではない @test(sake::guests d3d8fill::the_default_host_matches_windows)
fn pieces(polygon: &[Vertex]) -> Vec<[Vertex; 3]> {
    let mut pieces = clip::fan(polygon);
    let last = pieces.len().saturating_sub(1);
    for (at, [hub, _, end]) in pieces.iter_mut().enumerate() {
        hub.edge &= at == 0;
        end.edge &= at == last;
    }
    pieces
}

/// 画面の端で切り始める頂点の選び方 (D3D8.CLIP.PIECE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lead {
    /// 三つの頂点の一番左。
    Three,
    /// 初めの二つの頂点の左の方。
    Two,
}

impl Lead {
    /// `corners` を、選ぶ頂点から始まるように回す。
    ///
    /// # 契約
    /// - 後: 並びの向きは変わらない。同じ所なら前の頂点から始める @test(sake::guests d3d8planes::the_default_host_matches_windows)
    fn turned(self, corners: [Vertex; 3], view: &View) -> [Vertex; 3] {
        match (self, corners) {
            (Lead::Three, corners) => turned(corners, |vertex| vertex.left(view)),
            (Lead::Two, [a, b, c]) if b.left(view) < a.left(view) => [b, c, a],
            (Lead::Two, corners) => corners,
        }
    }
}

impl Brush<'_> {
    /// 三角形を描く。
    ///
    /// # 契約
    /// - 後: 覆う画素が、補間した値の色。平らな塗りなら一つ目の頂点の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &mut Target, &[Vertex; _]))]
    pub(super) fn triangle(&self, target: &mut Target<'_>, corners: &[Vertex; 3]) {
        if !self.pipeline.cull.keeps(area(corners)) {
            return;
        }
        let [first, _, _] = corners;
        let flat = self.pipeline.flat.then(|| first.values.diffuse());
        if self.pipeline.fill == Fill::Dots {
            for vertex in corners {
                self.point(target, &Vertex { values: flat.map(|hue| vertex.values.colored(hue)).absent(Absent::Omitted, vertex.values), ..*vertex });
            }
            return;
        }
        let [a, b, c] = corners.map(|vertex| vertex.clip.map(|place| Corner { place, values: vertex.values, edge: true }));
        let Some(((a, b), c)) = a.zip(b).zip(c) else {
            self.placed(target, corners, flat);
            return;
        };
        if ![a, b, c].iter().any(|corner| self.bounds.iter().any(|side| side.beyond(corner.place) < 0.0)) {
            self.spatial(target, *corners, Lead::Three, flat);
            return;
        }
        let polygon: Vec<Vertex> = clip::in_bounds(&[a, b, c], &self.bounds, self.pipeline.generation).into_iter().map(|corner| Vertex::cornered(corner, &self.pipeline.view, 0.0)).collect();
        // 左の端の外に頂点の無い多角形の、二つ目からの三角形は、扇の最後の頂点を見ずに切り始める。
        let is_left = polygon.iter().any(|vertex| vertex.clip.is_some_and(|place| Side::Left.beyond(place) < 0.0));
        for (at, piece) in pieces(&polygon).into_iter().enumerate() {
            self.spatial(target, piece, if at == 0 || is_left { Lead::Three } else { Lead::Two }, flat);
        }
    }

    /// 手前と奥の面の間にある、変換する頂点の三角形を描く。`lead` は画面の端で切り始める頂点の選び方。
    ///
    /// # 契約
    /// - 後: 画面の外へ出ていれば切った部分を描いた @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &mut Target, [Vertex; _], Lead, Option<[f32; _]>))]
    fn spatial(&self, target: &mut Target<'_>, corners: [Vertex; 3], lead: Lead, flat: Option<Rgba>) {
        let view = &self.pipeline.view;
        let from = lead.turned(corners, view).map(|vertex| Corner { place: vertex.clip.absent_default(Absent::Omitted), values: vertex.values, edge: vertex.edge });
        let Some(polygon) = clip::in_space(&from, view, self.pipeline.winds()) else {
            self.perspective(target, corners, Near::Scaled, flat);
            return;
        };
        let polygon: Vec<Vertex> = polygon.into_iter().map(|corner| Vertex::cornered(corner, view, -0.5)).collect();
        for piece in pieces(&polygon) {
            if self.pipeline.cull.keeps(area(&piece)) {
                self.perspective(target, piece, Near::Scaled, flat);
            }
        }
    }

    /// 画面の中の、切り取りの空間に位置のある三角形を描く。`near` は遠近の値の戻し方。
    ///
    /// # 契約
    /// - 後: 切り取りの空間で一番左の頂点から始めた、1/256 画素へ置いた頂点の平面の値で描いた @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &mut Target, [Vertex; _], Near, Option<[f32; _]>))]
    fn perspective(&self, target: &mut Target<'_>, corners: [Vertex; 3], near: Near, flat: Option<Rgba>) {
        let corners = turned(corners, |vertex| vertex.clip.map(|[x, _, _, _]| x).absent(Absent::Omitted, 0.0));
        self.surface(target, &corners.map(|vertex| Vertex { place: places(snap(vertex.place)), ..vertex }), near, flat);
    }

    /// 変換した頂点の三角形を描く。
    ///
    /// # 契約
    /// - 後: 描く先の外へ出ていれば切った部分を描いた @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &mut Target, &[Vertex; _], Option<[f32; _]>))]
    fn placed(&self, target: &mut Target<'_>, corners: &[Vertex; 3], flat: Option<Rgba>) {
        // 変換した頂点の位置は、ビューポートの左上から測ってあり、奥行はそのまま画面の値。
        let view = View { x: 0, y: 0, near: 0.0, far: 1.0, ..self.pipeline.view };
        let near = match self.pipeline.generation {
            _ if corners.iter().all(|vertex| vertex.values.rhw() == 1.0) => Near::Even,
            Generation::Eight => Near::Divided,
            Generation::Seven => Near::Scaled,
        };
        let corners = turned(*corners, |vertex| vertex.left(&view));
        let whole = corners.map(|vertex| Corner { place: vertex.place, values: vertex.values, edge: vertex.edge });
        let placed = corners.map(|vertex| vertex.place);
        let guarded = self.pipeline.generation == Generation::Seven && placed.iter().flatten().all(|at| (-GUARD..=GUARD).contains(at));
        if guarded || clip::fits(&placed, [view.width, view.height].map(f32::from)) {
            self.surface(target, &corners.map(|vertex| Vertex { place: places(snap(vertex.place)), ..vertex }), near, flat);
            return;
        }
        let polygon: Vec<Vertex> = clip::on_screen(&whole, &view).into_iter().map(|corner| Vertex::cornered(corner, &view, -0.5)).collect();
        for piece in pieces(&polygon) {
            self.perspective(target, piece, near, flat);
        }
    }

    /// 頂点 `corners` の三角形を、頂点の値の平面で描く。
    ///
    /// # 契約
    /// - 後: 覆う画素が平面の値の色。辺だけの塗りなら、切る前の辺の線 @test(sake::guests d3d8fill::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &mut Target, &[Vertex; _], Near, Option<[f32; _]>))]
    fn surface(&self, target: &mut Target<'_>, corners: &[Vertex; 3], near: Near, flat: Option<Rgba>) {
        if self.pipeline.fill == Fill::Wires {
            let [a, b, c] = corners;
            for (from, to) in [(a, b), (b, c), (c, a)].into_iter().filter(|(from, _)| from.edge) {
                let ends = [from, to];
                self.stroke(target, Segment { ends: ends.map(|vertex| snap(vertex.place)), values: ends.map(|vertex| near.weighed(vertex.values)), near }, flat);
            }
            return;
        }
        let places = Places::new(corners.map(|vertex| vertex.place));
        let values = corners.map(|vertex| near.weighed(vertex.values));
        let planes = Values::gathered(values.each_ref(), |values| places.plane(values));
        self.fill(target, corners.map(|vertex| snap(vertex.place)), &Slopes { planes, near, flat });
    }

    /// 頂点 `corners` の三角形の、ビューポートの中の画素を描く。
    ///
    /// # 契約
    /// - 後: 覆う画素が値の元 `surface` の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &mut Target, [Point<i32>; _], &Slopes))]
    fn fill(&self, target: &mut Target<'_>, corners: [Point<i32>; 3], surface: &Slopes) {
        let Some(cover) = Cover::new(corners) else { return };
        let [columns, rows] = self.window.clone();
        for row in cover.rows(rows) {
            for column in cover.span(row, columns.clone()) {
                self.dot(target, [column, row], &surface.spot([column, row], self.base));
            }
        }
    }
}
