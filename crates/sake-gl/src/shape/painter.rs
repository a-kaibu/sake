//! 頂点を点・線・多角形につなぎ、点を描く。

use sake_geom::Point;
use sake_num::{Absent, OrAbsent as _};
use crate::state::unit_coords;
use crate::shape::programmed::parts::{Part, parts};
use crate::names::PolygonMode;
use crate::enable::Cap;
use crate::format::Format;
use crate::light::Scales;
use crate::frame::pen::{Distance, Fragment, Pen, Rounding, Figure};
use crate::frame::{Bounds, Frame, indexed};
use crate::names::{Primitive, Shade};
use crate::shape::loom::Sheeted;
use crate::shape::camera::Vertex;
use crate::shape::corner::Corner;
use crate::shape::dot::{Disc, Square};
use crate::shape::fill::{Ties, held};
use crate::shape::grid::Window;
use crate::shape::thread::Phase;
use crate::state::Groups;
use crate::texture::cloth::{Coords, Slopes, Worn};
use crate::texture::Cloths;

/// 形を面に描くもの。
#[derive(Debug)]
pub struct Painter<'a> {
    /// 画素を書くもの。
    pub(super) pen: Pen<'a>,
    /// 画素の形式。
    pub(super) format: Format,
    /// 状態。
    pub(super) groups: &'a Groups,
    /// 窓。
    pub(super) window: Window,
    /// 面の幅と高さ。
    pub(super) size: [u32; 2],
    /// 面と窓の重なり。
    pub(super) visible: Bounds,
    /// 破線の数えた画素。
    pub(super) counted: u32,
    /// 滑らかな破線の、次の線の始まる所。
    pub(super) phase: Phase,
    /// 文脈に残るテクスチャの座標の傾き。
    pub(super) slopes: &'a mut Slopes,
    /// 辺の上の画素の持ち主。
    pub(super) ties: Ties,
    /// 多角形の模様 (glPolygonStipple) を掛けるか。線と点を四角形にして塗る間は掛けない。
    pub(super) patterned: bool,
    /// 複数の標本の面の一枚を描くなら、その標本の画素の中心からの位置 (1/16 画素)。
    pub(super) sample: Option<[i8; 2]>,
}

impl<'a> Painter<'a> {
    /// 形式 `format` の面 `frame` に、状態 `groups` で描くもの。
    ///
    /// # 契約
    /// - 後: 窓は今の glViewport のもの @test(sake-gl shape::tests::shapes_join_their_vertices)
    #[must_use]
    pub fn new(frame: &'a mut Frame, format: Format, groups: &'a Groups, cloths: Cloths<'a>, slopes: &'a mut Slopes) -> Painter<'a> {
        let sake_geom::Size { width: wide, height: high } = frame.size();
        let visible = frame.bounds().within(groups.viewport.area);
        // GL_MULTISAMPLE を切ると、全ての標本が画素の中心で決まる。
        let sample = frame.sample().filter(|_| groups.enables.has(Cap::Multisample));
        let mut cloths = cloths.into_iter();
        let mut pen = Pen::new(frame, groups, cloths.next());
        pen.cover(cloths);
        Painter { pen, format, groups, window: Window::new(&groups.viewport, high).driven(groups.exact), size: [wide, high], visible, counted: 0, phase: Phase::default(), slopes, ties: if groups.exact { Ties::Direct3d { upper: true } } else { Ties::Generic }, sample, patterned: true }
    }

    /// 機能 `cap` が入っているか。
    ///
    /// # 契約
    /// - 後: glEnable で入れたものなら真 @test(sake-gl shape::tests::shapes_join_their_vertices)
    pub(super) const fn has(&self, cap: Cap) -> bool {
        self.groups.enables.has(cap)
    }

    /// テクスチャを貼って描くか。
    ///
    /// # 契約
    /// - 後: 作ったときに貼るものがあれば真 @test(sake-gl texture::cloth::tests::cloths_dress_their_fragments)
    pub(super) fn is_dressed(&self) -> bool {
        matches!(self.pen.cloth(), Some(cloth) if !cloth.leaves() || self.pen.over().any(|over| !over.leaves()))
    }

    /// 先に貼るテクスチャの単位。貼るものが無ければ 0。
    pub(super) fn first_unit(&self) -> usize {
        self.pen.cloth().map(|cloth| cloth.unit).absent(Absent::Unset, 0)
    }

    /// 角 `corner` の、画素ごとに変わらない所。
    ///
    /// # 契約
    /// - 後: 角の座標と、角の霧 @test(sake-gl texture::cloth::tests::cloths_dress_their_fragments)
    pub(super) fn worn(&self, corner: &Corner) -> Worn {
        Worn { coords: Coords::still(unit_coords(&corner.coords, self.first_unit())), left: self.has(Cap::Fog).then_some(corner.fog) }
    }

    /// 平らに塗るか。
    ///
    /// # 契約
    /// - 後: glShadeModel が GL_FLAT なら真 @test(sake-gl shape::tests::flat_shapes_take_one_color)
    pub(super) fn is_flat(&self) -> bool {
        self.groups.shade == Shade::Flat
    }

    /// 角 `corner` の、霧を掛けた色。
    ///
    /// # 契約
    /// - 後: 貼るテクスチャがあれば (霧は合わせた後に掛けるので) 同じ色。霧が切れていれば同じ色 @test(sake-gl shape::tests::points_are_squares_or_discs)
    pub(super) fn fogged(&self, corner: &Corner) -> [f32; 4] {
        let fog = &self.groups.fog;
        if self.has(Cap::Fog) && !self.is_dressed() { fog.over(corner.color, fog.factor(corner.eye), indexed(self.format)) } else { corner.color }
    }

    /// 一色の多角形と線の、色の丸め方。
    ///
    /// # 契約
    /// - 後: 霧か光が入っていれば [`Rounding::Span`]、他は [`Rounding::Nearest`] @test(sake-gl shape::tests::flat_shapes_take_one_color)
    pub(super) const fn span(&self) -> Rounding {
        if self.has(Cap::Fog) || self.has(Cap::Lighting) { Rounding::Span } else { Rounding::Nearest }
    }

    /// フレームバッファーのオブジェクトに描くなら、画面の上下を返さない。
    ///
    /// # 契約
    /// - 後: Direct3D の辺の持ち主は、面の行が上がる向きに合わせる @test(sake::guests gl2round::the_default_host_matches_windows)
    #[must_use]
    pub(crate) const fn onto(mut self, offscreen: bool) -> Self {
        if offscreen && self.groups.exact {
            self.ties = Ties::Direct3d { upper: false };
        }
        self
    }

    /// 形 `primitive` を頂点 `vertices` で描く。
    ///
    /// # 契約
    /// - 後: 仕様の並びの形。足りない頂点は描かない @test(sake-gl shape::tests::shapes_join_their_vertices)
    #[flux_rs::spec(fn(&mut Self, Primitive, &[Vertex]))]
    pub fn draw(&mut self, primitive: Primitive, vertices: &[Vertex]) {
        if self.pen.bounds().is_empty() {
            return;
        }
        if self.split_as_the_driver_does(primitive, vertices) {
            return;
        }
        match primitive {
            Primitive::Points => {
                for vertex in vertices.iter().filter(|vertex| vertex.corner.seen()) {
                    self.point(&Corner { color: self.fogged(&vertex.corner), ..vertex.corner }, 0.0);
                }
            }
            Primitive::Lines => {
                for pair in vertices.as_chunks::<2>().0 {
                    self.counted = 0;
                    self.segment(pair.map(|vertex| vertex.corner), true, 0.0);
                }
            }
            Primitive::LineStrip => self.strip(vertices.iter().zip(vertices.iter().skip(1))),
            Primitive::LineLoop if vertices.len() >= 2 => self.strip(vertices.iter().zip(vertices.iter().cycle().skip(1))),
            Primitive::LineLoop => {}
            Primitive::Triangles => vertices.as_chunks::<3>().0.iter().for_each(|corners| self.polygon(corners, 2)),
            Primitive::TriangleStrip => {
                for (corners, turned) in vertices.array_windows::<3>().zip([false, true].into_iter().cycle()) {
                    let [a, b, c] = *corners;
                    self.polygon(&if turned { [b, a, c] } else { [a, b, c] }, 2);
                }
            }
            Primitive::TriangleFan => {
                if let Some((first, rest)) = vertices.split_first() {
                    for [b, c] in rest.array_windows::<2>() {
                        self.polygon(&[*first, *b, *c], 2);
                    }
                }
            }
            Primitive::Quads => vertices.as_chunks::<4>().0.iter().for_each(|corners| self.quad(corners)),
            Primitive::QuadStrip => vertices.array_windows::<4>().step_by(2).for_each(|[a, b, c, d]| self.polygon(&[*a, *b, *d, *c], 2)),
            Primitive::Polygon => {
                if vertices.len() >= 3 {
                    self.polygon(vertices, 0);
                }
            }
        }
    }

    /// ドライバーのある機械の、塗る四角形と多角形。互換パックは三角形に分けて塗る ([`parts`])。分けたら真。
    ///
    /// # 契約
    /// - 後: 分けた三角形を、平らな色を決める頂点を先頭の印にして描いた @test(sake::guests gl2round::the_default_host_matches_windows)
    fn split_as_the_driver_does(&mut self, primitive: Primitive, vertices: &[Vertex]) -> bool {
        let filled = self.groups.polygon.modes == [PolygonMode::Fill; 2] && !self.is_softened();
        if !(self.groups.exact && filled && matches!(primitive, Primitive::Quads | Primitive::QuadStrip | Primitive::Polygon)) {
            return false;
        }
        for part in parts(primitive, vertices.len()) {
            let Part::Triangle { corners, .. } = part else { continue };
            let provoking = part.provoking(primitive);
            let leading = corners.iter().position(|&corner| corner == provoking).absent(Absent::NotFound, 0);
            let found: Vec<Vertex> = corners.iter().filter_map(|&corner| vertices.get(corner).copied()).collect();
            if found.len() == corners.len() {
                self.polygon(&found, leading);
            }
        }
        true
    }

    /// つながった線 `pairs` を描く。破線は続く。
    ///
    /// # 契約
    /// - 後: 二つずつの頂点の線 @test(sake-gl shape::tests::shapes_join_their_vertices)
    fn strip<'v>(&mut self, pairs: impl Iterator<Item = (&'v Vertex, &'v Vertex)>) {
        for (at, (from, to)) in pairs.enumerate() {
            self.segment([from.corner, to.corner], at == 0, 0.0);
        }
    }

    /// 単位 1 のテクスチャの座標の平面を、三角形 `corners` のものにする。
    ///
    /// # 契約
    /// - 後: 角の座標を割る数で割った平面 @test(sake::guests gl2multi::the_default_host_matches_windows)
    pub(super) fn lay_across(&mut self, corners: [&Corner; 3]) {
        let window = &self.window;
        self.pen.lay(|unit| Sheeted::across(corners.map(|corner| window.spot(corner.clip)), corners.map(|corner| corner.woven(unit))));
        self.pen.weigh(|| Sheeted::across(corners.map(|corner| window.spot(corner.clip)), corners.map(Corner::weights)));
    }

    /// 単位 1 のテクスチャの座標の平面を、線 `ends` のものにする。
    ///
    /// # 契約
    /// - 後: 端の座標を割る数で割った平面 @test(sake::guests gl2multi::the_default_host_matches_windows)
    pub(super) fn lay_along(&mut self, ends: &[Corner; 2]) {
        let window = &self.window;
        self.pen.lay(|unit| Sheeted::along(ends.map(|corner| window.spot(corner.clip)), ends.map(|corner| corner.woven(unit))));
        self.pen.weigh(|| Sheeted::along(ends.map(|corner| window.spot(corner.clip)), ends.map(|corner| corner.weights())));
    }

    /// 滑らかな形の色に掛ける、成分の倍率。
    ///
    /// # 契約
    /// - 後: 番号の形式では 1 @test(sake-gl shape::tests::smooth_shapes_cover_their_edges)
    pub(super) fn scales(&self) -> [f32; 4] {
        Scales::drawn(self.format).get()
    }

    /// 点を描く。色は霧を掛けたもの。奥行きに `lift` を足す。
    ///
    /// # 契約
    /// - 後: GL_POINT_SMOOTH なら円 (テクスチャの座標は割る数で割らない)、他は四角 @test(sake-gl shape::tests::points_are_squares_or_discs)
    #[flux_rs::spec(fn(&mut Self, &Corner, f32))]
    pub(super) fn point(&mut self, corner: &Corner, lift: f32) {
        if self.sample.is_some() {
            self.square(corner, lift);
            return;
        }
        let [_, _, z] = Window::divide(corner.clip);
        let worn = self.worn(corner);
        self.pen.lay(|unit| Sheeted::still(unit_coords(&corner.coords, unit)));
        self.pen.weigh(|| {
            let [first, second, inverse] = corner.weights();
            Sheeted::still([first, second, 0.0, inverse])
        });
        let (distance, bounds, size) = (Distance::Window(self.window.depth(z) + lift), self.pen.bounds(), self.groups.point_size);
        let [red, green, blue, alpha] = corner.color;
        if self.has(Cap::PointSmooth) {
            // 丸い点は、実機では割る数で割らずに拾う。
            let worn = Worn { coords: Coords::undivided(unit_coords(&corner.coords, self.first_unit())), ..worn };
            let disc = Disc::new(self.window.spot(corner.clip), size);
            let [columns, rows] = disc.reach();
            for y in held(rows.clone(), bounds.bottom..bounds.top) {
                for x in held(columns.clone(), bounds.left..bounds.right) {
                    let covered = disc.covered(Point { x: i64::from(x), y: i64::from(y) });
                    if covered > 0.0 {
                        self.pen.put_on(&Fragment { x, y, color: [red, green, blue, alpha * (covered / 16.0)], distance, rounding: Rounding::Image, figure: Figure::Point }, Some(&worn));
                    }
                }
            }
            return;
        }
        let [(red_bits, _), ..] = self.format.channels();
        let whole = red_bits == 8 && !indexed(self.format);
        let rounding = if whole || self.has(Cap::Fog) || self.has(Cap::Lighting) { Rounding::Image } else { Rounding::Nearest };
        let Square { corner: [left, bottom], side } = Square::new(self.window.spot(corner.clip), size);
        for y in held(bottom..bottom.saturating_add(side), bounds.bottom..bounds.top) {
            for x in held(left..left.saturating_add(side), bounds.left..bounds.right) {
                self.pen.put_on(&Fragment { x, y, color: corner.color, distance, rounding, figure: Figure::Point }, Some(&worn));
            }
        }
    }
}
