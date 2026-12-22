//! 頂点: 頂点の形 (D3DFVF) のバイトから、画面の位置と補間する値を作る。
//!
//! 節: D3D9.DRAW.XYZ (WORLD・VIEW・PROJECTION の積を先に作り、行のベクトルに掛け、w の逆数を掛けてビューポートへ置く。どれも単精度)、
//! D3D9.DRAW.POINTSIZE、D3D9.DRAW.STRIDE (形の後ろのバイトは読まない)。

use super::clip::{Corner, DEPTHS, SIDES, Side};
use super::color::{Rgba, byte, color, share};
use super::stage::{STAGES, Stage};
use super::texgen::{Matrix, Seen, Stray, product, through, turned};

/// 補間する値の数: 奥行、同次の座標の逆数、色、反射の色、段ごとの座標の横・縦・割る値。
const COUNT: usize = 34;
/// 遠近で割る値の始まり。
const NEAR: usize = 2;
/// 段の座標の始まり。
const SETS: usize = 10;

/// 頂点の持つ値の一揃い。その平面も同じ形で持つ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Values<T = f32>([T; COUNT]);

impl Values {
    /// 奥行 `z`、同次の座標の逆数 `rhw`、色、反射の色、段ごとの座標の一揃い。
    ///
    /// # 契約
    /// - 後: 渡した値を持つ一揃い @test(sake::guests d3d8scene::the_default_host_matches_windows) @kani(fixed3d_values)
    ///
    /// 篩型で絞らない: 値はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(f32, f32, [f32; _], [f32; _], [[f32; _]; _]) -> Self)]
    pub(super) fn new(z: f32, rhw: f32, diffuse: Rgba, specular: Rgba, sets: [[f32; 3]; STAGES]) -> Self {
        let mut made = [0.0; COUNT];
        let parts = [z, rhw].into_iter().chain(diffuse).chain(specular).chain(sets.into_iter().flatten());
        for (place, value) in made.iter_mut().zip(parts) {
            *place = value;
        }
        Values(made)
    }

    /// 遠近で割る値だけに `rhw` を掛けた一揃い。
    ///
    /// # 契約
    /// - 後: 奥行と同次の座標の逆数は変わらない @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(Self, f32) -> Self)]
    pub(super) fn weighed(mut self, rhw: f32) -> Self {
        for value in self.0.iter_mut().skip(NEAR) {
            *value *= rhw;
        }
        self
    }

    /// 遠近で割る値だけを `rhw` で割った一揃い。
    ///
    /// # 契約
    /// - 後: 奥行と同次の座標の逆数は変わらない @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(Self, f32) -> Self)]
    pub(super) fn divided(mut self, rhw: f32) -> Self {
        for value in self.0.iter_mut().skip(NEAR) {
            *value /= rhw;
        }
        self
    }

    /// 色と反射の色を 8 ビットへ丸めた一揃い。
    ///
    /// # 契約
    /// - 後: 他の値は変わらない @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> Self)]
    pub(super) fn rounded(mut self) -> Self {
        for value in self.0.iter_mut().skip(NEAR).take(SETS.saturating_sub(NEAR)) {
            *value = share(byte(*value));
        }
        self
    }

    /// 奥行を `depth`、同次の座標の逆数を `rhw` に替えた一揃い。
    ///
    /// # 契約
    /// - 後: 他の値は変わらない @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(Self, f32, f32) -> Self)]
    pub(super) const fn set_at(mut self, depth: f32, rhw: f32) -> Self {
        let [z, place, ..] = &mut self.0;
        *z = depth;
        *place = rhw;
        self
    }

    /// 色を `diffuse` に替えた一揃い。
    ///
    /// # 契約
    /// - 後: 他の値は変わらない @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(Self, [f32; _]) -> Self)]
    pub(super) fn colored(mut self, diffuse: Rgba) -> Self {
        for (place, value) in self.0.iter_mut().skip(NEAR).zip(diffuse) {
            *place = value;
        }
        self
    }

    /// どの段の座標も `place` に替えた一揃い。
    ///
    /// # 契約
    /// - 後: 他の値は変わらず、割る値は 1 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(Self, [f32; _]) -> Self)]
    pub(super) fn spread_over(mut self, [u, v]: [f32; 2]) -> Self {
        for (place, value) in self.0.iter_mut().skip(SETS).zip([u, v, 1.0].into_iter().cycle()) {
            *place = value;
        }
        self
    }

    /// 二つの一揃いの、同じ値どうしの `join`。
    ///
    /// # 契約
    /// - 後: 値ごとの答え @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &Self, F) -> Self)]
    pub(super) fn joined<F: Fn(f32, f32) -> f32>(&self, other: &Self, join: F) -> Self {
        let mut made = *self;
        for (value, other) in made.0.iter_mut().zip(other.0) {
            *value = join(*value, other);
        }
        made
    }

    /// 三つの一揃いの、同じ値の三つ組の `make`。
    ///
    /// # 契約
    /// - 後: 値ごとの答え @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn([&Self; _], F) -> Values<T>)]
    pub(super) fn gathered<T: Copy + Default, F: Fn([f32; 3]) -> T>([a, b, c]: [&Self; 3], make: F) -> Values<T> {
        let mut made = [T::default(); COUNT];
        for (place, ((a, b), c)) in made.iter_mut().zip(a.0.iter().zip(b.0).zip(c.0)) {
            *place = make([*a, b, c]);
        }
        Values(made)
    }
}

impl<T: Copy + Default> Values<T> {
    /// 奥行。
    ///
    /// # 契約
    /// - 後: 作るときに渡した値 @kani(fixed3d_values)
    #[flux_rs::spec(fn(&Self) -> T)]
    pub(super) const fn depth(&self) -> T {
        let [z, ..] = self.0;
        z
    }

    /// 同次の座標の逆数。
    ///
    /// # 契約
    /// - 後: 作るときに渡した値 @kani(fixed3d_values)
    #[flux_rs::spec(fn(&Self) -> T)]
    pub(super) const fn rhw(&self) -> T {
        let [_, rhw, ..] = self.0;
        rhw
    }

    /// 色。
    ///
    /// # 契約
    /// - 後: 作るときに渡した値 @kani(fixed3d_values)
    #[flux_rs::spec(fn(&Self) -> [T; _])]
    pub(super) const fn diffuse(&self) -> Rgba<T> {
        let [_, _, red, green, blue, alpha, ..] = self.0;
        [red, green, blue, alpha]
    }

    /// 反射の色。
    ///
    /// # 契約
    /// - 後: 作るときに渡した値 @kani(fixed3d_values)
    #[flux_rs::spec(fn(&Self) -> [T; _])]
    pub(super) const fn specular(&self) -> Rgba<T> {
        let [_, _, _, _, _, _, red, green, blue, alpha, ..] = self.0;
        [red, green, blue, alpha]
    }

    /// 段 `stage` の座標の横・縦・割る値。
    ///
    /// # 契約
    /// - 後: 作るときに渡した値。無い段は既定の値 @kani(fixed3d_values)
    ///
    /// 篩型で絞らない: 段の番号はどの値でも (無ければ既定の値)
    #[flux_rs::spec(fn(&Self, usize) -> [T; _])]
    pub(super) fn coordinates_of(&self, stage: usize) -> [T; 3] {
        let start = stage.saturating_mul(3).saturating_add(SETS);
        self.0.get(start..).and_then(<[T]>::first_chunk::<3>).copied().unwrap_or_default()
    }
}

/// 点の大きさ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PointSize {
    /// 範囲で止める前の大きさ (点を捨てるかどうかはこれで決まる)。
    pub(super) raw: f32,
    /// 描く大きさ。
    pub(super) drawn: f32,
}

/// 画面に置いた頂点。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Vertex {
    /// 画面の位置。
    pub(super) place: [f32; 2],
    /// 補間する値。
    pub(super) values: Values,
    /// 変換する頂点の、切り取りの空間の位置。変換した頂点なら `None`。
    pub(super) clip: Option<[f32; 4]>,
    /// 点の大きさ。
    pub(super) size: PointSize,
    /// 同じ描画の前の形で切ったか。
    pub(super) cut: bool,
}

impl Vertex {
    /// 切り取りの空間の頂点 `corner` を、画面 `view` に置いた頂点。`shift` は左上の端に足す値。
    ///
    /// # 契約
    /// - 後: 奥行と同次の座標の逆数も、位置から作り直した頂点 (D3D8.CLIP.DEPTH) @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(Corner<[f32; _]>, &View, f32) -> Self)]
    pub(super) fn cornered(Corner { place, values }: Corner<[f32; 4]>, view: &View, shift: f32) -> Self {
        let [_, _, z, w] = place;
        let rhw = 1.0 / w;
        Vertex { place: view.screen(place, rhw, shift), values: values.set_at(view.depth(z, rhw), rhw), clip: Some(place), size: PointSize { raw: 1.0, drawn: 1.0 }, cut: false }
    }

    /// ビューポート `view` の外か。
    ///
    /// # 契約
    /// - 後: 変換する頂点なら切り取りの空間のどれかの面の外、変換した頂点なら端の外 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &View) -> bool)]
    pub(super) fn leaves(&self, view: &View) -> bool {
        let [x, y] = self.place;
        match self.clip {
            Some(place) => SIDES.iter().chain(&DEPTHS).any(|side| side.beyond(place) < 0.0),
            None => x < 0.0 || y < 0.0 || x > f32::from(view.width) || y > f32::from(view.height),
        }
    }

    /// ビューポート `view` に描く点の頂点。
    ///
    /// # 契約
    /// - 後: 中心が切り取りの空間の左右と上下の中にある変換する頂点か、四角がビューポートの外へ出る変換した頂点なら、値に同次の座標の逆数を掛けて戻し、他は同じ頂点 (D3D8.CLIP.POINT) @test(sake::guests d3d8rules::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &View) -> Self)]
    pub(super) fn cropped(&self, view: &View) -> Self {
        let half = self.size.drawn / 2.0;
        let is_in = |at: f32, size: u16| at - half >= 0.0 && at + half <= f32::from(size);
        let [x, y] = self.place;
        let is_kept = match self.clip {
            Some(place) => SIDES.iter().any(|side| side.beyond(place) < 0.0),
            None => is_in(x, view.width) && is_in(y, view.height),
        };
        if is_kept {
            return *self;
        }
        let rhw = 1.0 / (1.0 / self.values.rhw());
        Vertex { values: self.values.weighed(rhw).weighed(1.0 / rhw).set_at(self.values.depth(), rhw), ..*self }
    }

    /// ビューポート `view` の、画素の中心から半画素の外の辺 `side` の外か。
    ///
    /// # 契約
    /// - 後: 変換する頂点なら切り取りの空間の面の外。変換した頂点は、奥行の面の外へは出ない @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, Side, &View) -> bool)]
    pub(super) fn passes(&self, side: Side, view: &View) -> bool {
        let ([x, y], [width, height]) = (self.place, [view.width, view.height].map(f32::from));
        match (self.clip, side) {
            (Some(place), side) => side.beyond(place) < 0.0,
            (None, Side::Left) => x < -0.5,
            (None, Side::Right) => x > width - 0.5,
            (None, Side::Top) => y < -0.5,
            (None, Side::Bottom) => y > height - 0.5,
            (None, Side::Near | Side::Far) => false,
        }
    }

    /// 切り始める頂点を選ぶ、左からの順の値。
    ///
    /// # 契約
    /// - 後: 画面の横と縦の位置。前の形で切った頂点は、切り取りの空間の (同次の座標を掛けた) 横の位置 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &View) -> [f32; _])]
    pub(super) fn left(&self, view: &View) -> [f32; 2] {
        let [x, y] = self.place;
        match self.clip {
            _ if !self.cut => [x, y],
            Some([x, _, _, _]) => [x, y],
            None => [(x / (f32::from(view.width) / 2.0) - 1.0) / self.values.rhw(), y],
        }
    }
}

/// 頂点の形 (D3DFVF)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Layout {
    /// 変換した位置 (XYZRHW) か。
    placed: bool,
    /// 法線を持つか。
    normal: bool,
    /// 点の大きさを持つか。
    size: bool,
    /// 色を持つか。
    diffuse: bool,
    /// 反射の色を持つか。
    specular: bool,
    /// 座標の組の数。
    sets: u32,
    /// 座標の組ごとの数の印 (D3DFVF_TEXCOORDSIZE)。
    counts: u32,
}

impl Layout {
    /// 形 `fvf` の頂点。
    ///
    /// # 契約
    /// - 拒む: 位置が XYZ と XYZRHW でないか、測っていない桁があれば `None`
    /// - 後: 持つ値の印 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 形はどの値でも (桁を取り出すだけ)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    pub(in crate::win) const fn of(fvf: u32) -> Option<Self> {
        let (placed, sets) = (fvf & 0xF00F == 4, fvf >> 8 & 0xF);
        if !placed && fvf & 0xF00F != 2 || sets > 8 {
            return None;
        }
        Some(Layout { placed, normal: fvf & 0x10 != 0, size: fvf & 0x20 != 0, diffuse: fvf & 0x40 != 0, specular: fvf & 0x80 != 0, sets, counts: fvf >> 16 })
    }

    /// 反射の色を持つか。
    ///
    /// # 契約
    /// - 後: SPECULAR なら真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn shines(self) -> bool {
        self.specular
    }

    /// 変換した位置か。
    ///
    /// # 契約
    /// - 後: XYZRHW なら真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(in crate::win) const fn is_placed(self) -> bool {
        self.placed
    }

    /// 座標の組 `set` の数。
    ///
    /// # 契約
    /// - 後: 印の 0・1・2・3 が 2・3・4・1 @kani(fixed3d_layouts)
    ///
    /// 篩型で絞らない: 番号はどの値でも (桁を取り出すだけ)
    #[flux_rs::spec(fn(Self, u32) -> u32)]
    const fn count(self, set: u32) -> u32 {
        match self.counts.wrapping_shr(set.wrapping_mul(2)) & 3 {
            0 => 2,
            1 => 3,
            2 => 4,
            _ => 1,
        }
    }

    /// 頂点のバイト数。
    ///
    /// # 契約
    /// - 後: 持つ値の語の数の 4 倍 @kani(fixed3d_layouts)
    ///
    /// 篩型で絞らない: 数は証明が確かめる
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(in crate::win) fn bytes(self) -> u32 {
        let mut words: u32 = if self.placed { 4 } else { 3 };
        for (has, more) in [(self.normal, 3), (self.size, 1), (self.diffuse, 1), (self.specular, 1)] {
            if has {
                words = words.saturating_add(more);
            }
        }
        (0..self.sets).fold(words, |words, set| words.saturating_add(self.count(set))).saturating_mul(4)
    }
}

/// ビューポート。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::win) struct View {
    /// 左。
    pub(in crate::win) x: u16,
    /// 上。
    pub(in crate::win) y: u16,
    /// 幅。
    pub(in crate::win) width: u16,
    /// 高さ。
    pub(in crate::win) height: u16,
    /// 手前の奥行。
    pub(in crate::win) near: f32,
    /// 奥の奥行。
    pub(in crate::win) far: f32,
}

/// 変換する頂点の空間。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::win) struct Space {
    /// D3DTS_WORLD。
    pub(in crate::win) world: Matrix,
    /// D3DTS_VIEW。
    pub(in crate::win) view: Matrix,
    /// D3DTS_PROJECTION。
    pub(in crate::win) projection: Matrix,
    /// D3DRS_LOCALVIEWER。
    pub(in crate::win) local: bool,
    /// D3DRS_NORMALIZENORMALS。
    pub(in crate::win) unit: bool,
}

/// 点の大きさの決め方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::win) struct PointRule {
    /// D3DRS_POINTSIZE。
    pub(in crate::win) size: f32,
    /// D3DRS_POINTSIZE_MIN と D3DRS_POINTSIZE_MAX。
    pub(in crate::win) range: [f32; 2],
    /// D3DRS_POINTSCALEENABLE なら、D3DRS_POINTSCALE_A・B・C。
    pub(in crate::win) scale: Option<[f32; 3]>,
    /// 点の四角にテクスチャの全体を張るか (D3DRS_POINTSPRITEENABLE)。
    pub(in crate::win) sprite: bool,
}

impl PointRule {
    /// 大きさ `size` (無ければ状態の値) の点の大きさ。`seen` は、変換する頂点のカメラからの隔たりと、ビューポートの高さ。
    ///
    /// # 契約
    /// - 後: 変換する頂点だけを隔たりで縮め、大きい端、小さい端の順に止める @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(&Self, Option<f32>, Option<(f32, f32)>) -> PointSize)]
    fn size(&self, size: Option<f32>, seen: Option<(f32, f32)>) -> PointSize {
        let size = size.unwrap_or(self.size);
        let shrink = |[a, b, c]: [f32; 3], (far, height): (f32, f32)| height * size * (1.0 / (a + b * far + c * far * far)).sqrt();
        let raw = self.scale.zip(seen).map_or(size, |(scale, seen)| shrink(scale, seen));
        let [least, most] = self.range;
        PointSize { raw, drawn: raw.min(most).max(least) }
    }
}

/// 一回の描画の頂点を画面に置くもの。
#[derive(Clone, Debug)]
pub(super) struct Placer<'a> {
    /// 頂点の形。
    layout: Layout,
    /// 空間。
    space: &'a Space,
    /// WORLD・VIEW・PROJECTION の積。
    whole: Matrix,
    /// ビューポート。
    view: View,
    /// 点の大きさの決め方。
    points: PointRule,
    /// 段。
    stages: &'a [Stage<'a>; STAGES],
    /// 頂点に無い組の読み方。
    stray: Stray,
}

impl<'a> Placer<'a> {
    /// 形 `layout` の頂点を置くもの。
    ///
    /// # 契約
    /// - 後: 三つの行列の積と、無い組の読み方を先に決めたもの @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Layout, &Space, View, PointRule, &[Stage; _]) -> Self)]
    pub(super) fn new(layout: Layout, space: &'a Space, view: View, points: PointRule, stages: &'a [Stage<'a>; STAGES]) -> Self {
        let stray = Stray::of(stages.iter().map_while(|stage| stage.is_on().then_some(stage.coordinates)), layout.sets);
        Placer { layout, space, whole: product(&product(&space.world, &space.view), &space.projection), view, points, stages, stray }
    }

    /// バイト `raw` の頂点。
    ///
    /// # 契約
    /// - 拒む: 頂点のバイトが足りなければ `None`
    /// - 後: 画面に置いた頂点。無い色は白、無い反射の色は 0 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: バイトはどの値でも (足りなければ拒む)
    #[flux_rs::spec(fn(&Self, &[u8]) -> Option<Vertex>)]
    pub(super) fn vertex(&self, raw: &[u8]) -> Option<Vertex> {
        let words: Vec<u32> = raw.as_chunks::<4>().0.iter().map(|bytes| u32::from_le_bytes(*bytes)).collect();
        let mut rest = words.as_slice();
        let mut take = |has: bool, count: usize| {
            let (head, tail) = rest.split_at_checked(if has { count } else { 0 })?;
            rest = tail;
            Some(head)
        };
        let place = take(true, if self.layout.placed { 4 } else { 3 })?;
        let normal = take(self.layout.normal, 3)?;
        let size = take(self.layout.size, 1)?.first().map(|word| f32::from_bits(*word));
        let diffuse = color(take(self.layout.diffuse, 1)?.first().copied().unwrap_or(u32::MAX));
        let specular = color(take(self.layout.specular, 1)?.first().copied().unwrap_or(0));
        let mut sets = Vec::with_capacity(STAGES);
        for set in 0..self.layout.sets {
            sets.push(take(true, crate::guest::host_len(self.layout.count(set)))?);
        }
        if let Some(place) = place.first_chunk::<4>() {
            let [x, y, z, rhw] = place.map(f32::from_bits);
            let mut own = sets.iter();
            let sets = self.stages.each_ref().map(|stage| stage.coordinates.placed(own.next().is_some(), &sets));
            let (left, top) = (f32::from(self.view.x), f32::from(self.view.y));
            return Some(Vertex { place: [x - left, y - top], values: Values::new(z, rhw, diffuse, specular, sets), clip: None, size: self.points.size(size, None), cut: false });
        }
        let [x, y, z] = place.first_chunk::<3>()?.map(f32::from_bits);
        let camera = through(through([x, y, z, 1.0], &self.space.world), &self.space.view);
        let turn = |normal: &[u32; 3]| turned(normal.map(f32::from_bits), (&self.space.world, &self.space.view), self.space.unit);
        let seen = Seen { place: camera, normal: normal.first_chunk::<3>().map_or([0.0; 3], turn), local: self.space.local };
        let sets = self.stages.each_ref().map(|Stage { coordinates, .. }| {
            if coordinates.strays(self.layout.sets) { self.stray.read(place, &sets, &seen) } else { coordinates.made(&sets, &seen) }
        });
        let clip = through([x, y, z, 1.0], &self.whole);
        let [_, _, depth, w] = clip;
        let rhw = 1.0 / w;
        let [ex, ey, ez, _] = camera;
        let far = (ex * ex + ey * ey + ez * ez).sqrt();
        Some(Vertex {
            place: self.view.screen(clip, rhw, 0.0),
            values: Values::new(self.view.depth(depth, rhw), rhw, diffuse, specular, sets),
            clip: Some(clip),
            size: self.points.size(size, Some((far, f32::from(self.view.height)))),
            cut: false,
        })
    }
}

impl View {
    /// 切り取りの空間の奥行 `z` (`rhw` は w の逆数) の、画面の奥行。
    ///
    /// # 契約
    /// - 後: 割った値を、手前から奥への割合にした値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(&Self, f32, f32) -> f32)]
    pub(super) fn depth(&self, z: f32, rhw: f32) -> f32 {
        self.near + (z * rhw) * (self.far - self.near)
    }

    /// 切り取りの空間の位置 `clip` (`rhw` は w の逆数) の、画面の位置。`shift` は左上の端に足す値。
    ///
    /// # 契約
    /// - 後: 単精度で、中央に、中央からの割合と半分の大きさの積を足した位置 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Self, [f32; _], f32, f32) -> [f32; _])]
    pub(super) fn screen(&self, [x, y, _, _]: [f32; 4], rhw: f32, shift: f32) -> [f32; 2] {
        let [across, down] = [self.width, self.height].map(|size| f32::from(size) / 2.0);
        let (middle, center) = (f32::from(self.x) + shift + across, f32::from(self.y) + shift + down);
        [x * rhw * across + middle, center - y * rhw * down]
    }
}
