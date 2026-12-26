//! 形の組み立てと、一回の描画。
//!
//! 節: D3D9.DRAW.ASSEMBLY (帯の奇数番目は後ろの二つを入れ替え、扇は一つ目の頂点を最後に置く)。線は [`super::segment`]、三角形は [`super::triangle`] が描く。

use super::color::Rgba;
use super::program::{CONSTANTS, PixelProgram};
use super::clip::{SIDES, Side};
use super::color::color;
use super::cover::point;
use super::pixel::{Output, Target};
use super::plane::Even;
use super::stage::{Chain, STAGES, Stage};
use super::layout::Layout;
use super::process::Shaded;
use super::space::Space;
use sake_mem::guest::host_len;
use super::vertex::{Placer, PointRule, Vertex, View};

/// 描く形 (D3DPRIMITIVETYPE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// 点。
    Points,
    /// 二つずつの線。
    Lines,
    /// 続く線。
    LineStrip,
    /// 三つずつの三角形。
    Triangles,
    /// 帯。
    Strip,
    /// 扇。
    Fan,
}

impl Shape {
    /// 番号 `code` (D3DPRIMITIVETYPE) の形。
    ///
    /// # 契約
    /// - 拒む: 1 から 6 でなければ `None`
    /// - 後: 番号の形 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[must_use]
    pub const fn of(code: u32) -> Option<Self> {
        Some(match code {
            1 => Shape::Points,
            2 => Shape::Lines,
            3 => Shape::LineStrip,
            4 => Shape::Triangles,
            5 => Shape::Strip,
            6 => Shape::Fan,
            _ => return None,
        })
    }

    /// `count` 個の形の頂点の数。
    ///
    /// # 契約
    /// - 後: 形ごとの数。32 ビットに収まらなければ端 @kani(fixed3d_shapes)
    ///
    /// 篩型で絞らない: 数はどの値でも (収まらなければ端で止まる)
    #[must_use]
    pub const fn vertices(self, count: u32) -> u32 {
        match self {
            Shape::Points => count,
            Shape::Lines => count.saturating_mul(2),
            Shape::LineStrip => count.saturating_add(1),
            Shape::Triangles => count.saturating_mul(3),
            Shape::Strip | Shape::Fan => count.saturating_add(2),
        }
    }

    /// 番号の並び `order` の点。
    ///
    /// # 契約
    /// - 後: 点の形なら並びの全て、他は空 @kani(fixed3d_pieces)
    ///
    /// 篩型で絞らない: 番号はどの値でも (並べるだけ)
    pub(super) const fn points(self, order: &[usize]) -> &[usize] {
        match self {
            Shape::Points => order,
            Shape::Lines | Shape::LineStrip | Shape::Triangles | Shape::Strip | Shape::Fan => &[],
        }
    }

    /// 番号の並び `order` の線の両端。
    ///
    /// # 契約
    /// - 後: 線の形なら二つずつか隣どうし、他は空 @kani(fixed3d_pieces)
    ///
    /// 篩型で絞らない: 番号はどの値でも (並べるだけ)
    pub(super) fn edges(self, order: &[usize]) -> Vec<[usize; 2]> {
        match self {
            Shape::Lines => order.as_chunks::<2>().0.to_vec(),
            Shape::LineStrip => order.array_windows::<2>().copied().collect(),
            Shape::Points | Shape::Triangles | Shape::Strip | Shape::Fan => Vec::new(),
        }
    }

    /// 番号の並び `order` の三角形の頂点。
    ///
    /// # 契約
    /// - 後: 帯は一つおきに後の二つを入れ替え、扇は初めの頂点を最後に置く。三角形の形でなければ空 @kani(fixed3d_pieces)
    ///
    /// 篩型で絞らない: 番号はどの値でも (並べるだけ)
    pub(super) fn faces(self, order: &[usize]) -> Vec<[usize; 3]> {
        match self {
            Shape::Triangles => order.as_chunks::<3>().0.to_vec(),
            Shape::Strip => {
                let turns = [false, true].into_iter().cycle();
                order.array_windows::<3>().zip(turns).map(|([a, b, c], odd)| if odd { [*a, *c, *b] } else { [*a, *b, *c] }).collect()
            }
            Shape::Fan => {
                let (hub, rim) = order.split_at(order.len().min(1));
                hub.iter().flat_map(|hub| rim.array_windows::<2>().map(|[a, b]| [*a, *b, *hub])).collect()
            }
            Shape::Points | Shape::Lines | Shape::LineStrip => Vec::new(),
        }
    }
}

/// 描かない向き (D3DCULL)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cull {
    /// 全て描く。
    Nothing,
    /// 時計回りを描かない。
    Clockwise,
    /// 反時計回りを描かない。
    Counterclockwise,
}

impl Cull {
    /// 番号 `code` (D3DCULL) の向き。
    ///
    /// # 契約
    /// - 後: 番号の向き。列挙に無い番号は、x86 の実行系では反時計回り (D3D9.CULL.BAD) @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (全ての語で定まる)
    #[must_use]
    pub const fn of(code: u32) -> Self {
        match code {
            1 => Cull::Nothing,
            2 => Cull::Clockwise,
            _ => Cull::Counterclockwise,
        }
    }

    /// 面積 `area` (画面で時計回りが正) の三角形を描くか。
    ///
    /// # 契約
    /// - 後: 面積が無いか、描かない向きなら偽 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 面積はどの値でも
    pub(super) fn keeps(self, area: f64) -> bool {
        match self {
            Cull::Nothing => area != 0.0,
            Cull::Clockwise => area < 0.0,
            Cull::Counterclockwise => area > 0.0,
        }
    }
}

/// 三角形の塗り方 (D3DFILLMODE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    /// 頂点に点を描く。
    Dots,
    /// 辺に線を描く。
    Wires,
    /// 中を塗る。
    Solid,
}

impl Fill {
    /// 番号 `code` (D3DFILLMODE) の塗り方。
    ///
    /// # 契約
    /// - 拒む: 1 から 3 でなければ `None`
    /// - 後: 番号の塗り方 @test(sake::guests d3d8fill::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[must_use]
    pub const fn of(code: u32) -> Option<Self> {
        match code {
            1 => Some(Fill::Dots),
            2 => Some(Fill::Wires),
            3 => Some(Fill::Solid),
            _ => None,
        }
    }
}

/// 一回の描画の状態。
#[derive(Clone, Debug)]
pub struct Pipeline<'a> {
    /// テクスチャの段。
    pub stages: [Stage<'a>; STAGES],
    /// D3DRS_TEXTUREFACTOR (D3DCOLOR)。
    pub factor: u32,
    /// 段の演算の代わりに画素の色を作る画素シェーダーと、その定数。
    pub shader: Option<(PixelProgram, [Rgba; CONSTANTS])>,
    /// 平らな塗りか (D3DSHADE_FLAT)。
    pub flat: bool,
    /// 描かない向き。
    pub cull: Cull,
    /// 段ごとの、座標の巻く向きの印 (D3DRS_WRAP0)。
    pub wraps: [u32; STAGES],
    /// 三角形の塗り方。
    pub fill: Fill,
    /// ビューポート。
    pub view: View,
    /// 変換する頂点の空間。
    pub space: Space,
    /// 点の大きさの決め方。
    pub points: PointRule,
    /// 画素の試験と書き込み。
    pub output: Output,
}

/// 一回の描画の、画素へ描くもの。
pub(super) struct Brush<'a> {
    /// 状態。
    pub(super) pipeline: &'a Pipeline<'a>,
    /// 段の手順。
    chain: Chain<'a>,
    /// 左右と上下より先に切る面。
    pub(super) bounds: Vec<Side>,
    /// 頂点の位置の元の画素。変換した頂点ならビューポートの左上、変換する頂点なら描く先の左上。
    pub(super) base: [u16; 2],
    /// 描く画素の、`base` からの横と縦の範囲 (ビューポートの中)。
    pub(super) window: [std::ops::Range<u16>; 2],
}

impl Pipeline<'_> {
    /// どれかの段の座標を巻くか (D3DRS_WRAP0)。
    ///
    /// # 契約
    /// - 後: 巻く向きの印があれば真 @test(sake::guests d3d8light::the_default_host_matches_windows)
    pub(super) fn winds(&self) -> bool {
        self.wraps.iter().any(|wrap| *wrap != 0)
    }

    /// 形 `layout` の頂点のバイト `vertices` を、番号の並び `order` の順に `shape` へ組んで描く。
    ///
    /// # 契約
    /// - 拒む: 頂点のバイトが足りないか、番号の頂点が無ければ、何も描かず `None`
    /// - 後: 描く先が、覆った画素だけ変わった。混ぜる重みが頂点に足りなければ何も描かず `Some(false)` @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(&Self, &mut Target, Layout, Shape, (&[&[u8]], &[usize])) -> Option<bool>)]
    pub fn draw(&self, target: &mut Target<'_>, layout: Layout, shape: Shape, (vertices, order): (&[&[u8]], &[usize])) -> Option<bool> {
        if !layout.is_placed() && self.space.worlds.len().saturating_sub(1) > host_len(layout.weights()) {
            return Some(false);
        }
        let placer = Placer::new(layout, &self.space, self.view, self.points, &self.stages);
        let mut placed = Vec::with_capacity(vertices.len());
        for raw in vertices {
            placed.push(placer.vertex(raw)?);
        }
        self.assemble(target, shape, (placed, order), (layout.is_placed(), layout.shines()))
    }

    /// 頂点シェーダーの出力 `made` を、番号の並び `order` の順に `shape` へ組んで描く。
    ///
    /// # 契約
    /// - 拒む: 番号の頂点が無ければ、何も描かず `None`
    /// - 後: 描く先が、覆った画素だけ変わった。反射の色は、どれかの頂点が書けば段が読める @test(sake::guests d3d8vsdraw::the_default_host_matches_windows)
    /// - 変える: target
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(&Self, &mut Target, Shape, (&[Shaded], &[usize])) -> Option<bool>)]
    pub fn draw_shaded(&self, target: &mut Target<'_>, shape: Shape, (made, order): (&[Shaded], &[usize])) -> Option<bool> {
        let mut placed = Vec::with_capacity(made.len());
        let mut shines = false;
        for vertex in made {
            shines = shines || vertex.specular.is_some();
            placed.push(Vertex::shaded(vertex, &self.view, &self.points, &self.stages));
        }
        self.assemble(target, shape, (placed, order), (false, shines))
    }

    /// 置いた頂点 `placed` を、番号の並び `order` の順に `shape` へ組んで描く。`is_placed` は変換した頂点の形か、`shines` は反射の色を持つか。
    ///
    /// # 契約
    /// - 拒む: 番号の頂点が無ければ、何も描かず `None`
    /// - 後: 覆った画素の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(&Self, &mut Target, Shape, (Vec<Vertex>, &[usize]), (bool, bool)) -> Option<bool>)]
    fn assemble(&self, target: &mut Target<'_>, shape: Shape, (mut placed, order): (Vec<Vertex>, &[usize]), (is_placed, shines): (bool, bool)) -> Option<bool> {
        if order.iter().any(|index| *index >= placed.len()) {
            return None;
        }
        let View { x, y, width, height, .. } = self.view;
        let (base, window) = if is_placed { ([x, y], [0..width, 0..height]) } else { ([0, 0], [x..x.saturating_add(width), y..y.saturating_add(height)]) };
        let brush = Brush { pipeline: self, chain: match &self.shader {
            Some((program, constants)) => Chain::shaded(&self.stages, program, constants).onto(target.format),
            None => Chain::new(&self.stages, color(self.factor), shines, self.output.specular),
        }, bounds: self.space.bounds(), base, window };
        for vertex in shape.points(order).iter().filter_map(|index| placed.get(*index)) {
            brush.point(target, vertex);
        }
        for ends in shape.edges(order) {
            brush.edge(target, &mut placed, ends);
        }
        for corners in shape.faces(order) {
            brush.face(target, &mut placed, corners);
        }
        Some(true)
    }
}

impl Brush<'_> {
    /// 頂点の並び `placed` の `order` の頂点に、切った形の印を付ける。
    ///
    /// # 契約
    /// - 後: `order` のどれかがビューポートの外で、どれもが同じ辺の外ではないなら、どれもが切った形の頂点。座標を巻くなら、形ごとに写した頂点を切るので印は残らない @test(sake::guests d3d8scene::the_default_host_matches_windows) @test(sake::guests d3d8light::the_default_host_matches_windows)
    /// - 変える: placed
    #[flux_rs::spec(fn(&Self, &mut [Vertex], &[usize]))]
    fn mark(&self, placed: &mut [Vertex], order: &[usize]) {
        let view = &self.pipeline.view;
        let corners = || order.iter().filter_map(|index| placed.get(*index));
        let hidden = SIDES.into_iter().any(|side| corners().all(|vertex| vertex.passes(side, view)));
        if !self.pipeline.winds() && !hidden && corners().any(|vertex| vertex.leaves(view)) {
            for index in order {
                if let Some(vertex) = placed.get_mut(*index) {
                    vertex.cut = true;
                }
            }
        }
    }

    /// 画素 `pixel` に値 `input` の色を描く。
    ///
    /// # 契約
    /// - 後: 描く先の画素が [`Output::draw`] の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target
    #[flux_rs::spec(fn(&Self, &mut Target, [u16; _], &V))]
    pub(super) fn dot<V: super::stage::Varied>(&self, target: &mut Target<'_>, pixel: [u16; 2], input: &V) {
        let ([column, row], [left, top]) = (pixel, self.base);
        self.pipeline.output.draw(target, [column.saturating_add(left), row.saturating_add(top)], &self.chain, input);
    }

    /// 点を描く。
    ///
    /// # 契約
    /// - 後: 点の四角の中の画素が、頂点の値の色。手前と奥の面か足した面の外の頂点は描かない @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target
    #[flux_rs::spec(fn(&Self, &mut Target, &Vertex))]
    pub(super) fn point(&self, target: &mut Target<'_>, vertex: &Vertex) {
        if vertex.clip.is_some_and(|place| self.bounds.iter().any(|side| side.beyond(place) < 0.0)) {
            return;
        }
        let [x, y] = vertex.place;
        let [across, down] = self.window.clone();
        let (columns, rows) = (point(x, vertex.size, across), point(y, vertex.size, down));
        let vertex = vertex.cropped(&self.pipeline.view);
        for row in rows {
            for column in columns.clone() {
                let along = |pixel: u16, at: f32| (f32::from(pixel) - at) / vertex.size.drawn + 0.5;
                let values = if self.pipeline.points.sprite { vertex.values.spread_over([along(column, x), along(row, y)]) } else { vertex.values };
                self.dot(target, [column, row], &Even(values));
            }
        }
    }

    /// 頂点の並び `placed` の、番号 `order` の線を描く。
    ///
    /// # 契約
    /// - 後: 線の画素と、切った線の頂点の印を書いた @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target, placed
    #[flux_rs::spec(fn(&Self, &mut Target, &mut [Vertex], [usize; _]))]
    fn edge(&self, target: &mut Target<'_>, placed: &mut [Vertex], order: [usize; 2]) {
        let [a, b] = order.map(|index| placed.get(index).copied());
        if let Some((a, b)) = a.zip(b) {
            let b = Vertex { values: b.values.wound(&a.values, &self.pipeline.wraps), ..b };
            self.line(target, &a, &b, self.pipeline.flat.then(|| a.values.diffuse()));
        }
        self.mark(placed, &order);
    }

    /// 頂点の並び `placed` の、番号 `order` の三角形を描く。
    ///
    /// # 契約
    /// - 後: 三角形の画素と、切った三角形の頂点の印を書いた @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target, placed
    #[flux_rs::spec(fn(&Self, &mut Target, &mut [Vertex], [usize; _]))]
    fn face(&self, target: &mut Target<'_>, placed: &mut [Vertex], order: [usize; 3]) {
        let [a, b, c] = order.map(|index| placed.get(index).copied());
        if let Some(((a, b), c)) = a.zip(b).zip(c) {
            let near = |vertex: Vertex| Vertex { values: vertex.values.wound(&a.values, &self.pipeline.wraps), ..vertex };
            self.triangle(target, &[a, near(b), near(c)]);
        }
        self.mark(placed, &order);
    }
}
