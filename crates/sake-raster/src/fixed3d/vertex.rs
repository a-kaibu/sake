//! 頂点: 頂点の形 (D3DFVF) のバイトから、画面の位置と補間する値を作る。
//!
//! 節: D3D9.DRAW.XYZ (WORLD・VIEW・PROJECTION の積を先に作り、行のベクトルに掛け、w の逆数を掛けてビューポートへ置く。どれも単精度)、
//! D3D9.DRAW.POINTSIZE、D3D9.DRAW.STRIDE (形の後ろのバイトは読まない)。

use sake_num::{Absent, OrAbsent as _};

use super::clip::{Corner, DEPTHS, SIDES, Side};
use super::color::{Rgba, bounded, byte, color, share};
use super::process::Shaded;
use super::layout::{Layout, Raw};
use super::space::{Frames, Seat, Space};
use super::stage::{STAGES, Stage};
use super::texgen::{Read, Seen, Stray};

/// 補間する値の数: 奥行、同次の座標の逆数、色、反射の色、段ごとの座標の横・縦・割る値、段ごとの座標の三つ目と四つ目の成分、霧の割合。
const COUNT: usize = 51;
/// 遠近で割る値の始まり。
const NEAR: usize = 2;
/// 段の座標の始まり。
const SETS: usize = 10;
/// 段の座標の三つ目の成分の始まり。
const THIRDS: usize = SETS + 3 * STAGES;
/// 段の座標の四つ目の成分の始まり。
const FOURTHS: usize = THIRDS + STAGES;

/// 頂点の持つ値の一揃い。その平面も同じ形で持つ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Values<T = f32>([T; COUNT]);

impl Values {
    /// 奥行と同次の座標の逆数 `near`、霧の割合 `fog`、色と反射の色 `colors`、段ごとの座標の一揃い。
    ///
    /// # 契約
    /// - 後: 渡した値を持つ一揃い @test(sake::guests d3d8scene::the_default_host_matches_windows) @kani(fixed3d_values)
    ///
    /// 篩型で絞らない: 値はどの値でも (覚えるだけ)
    pub(super) fn new((z, rhw): (f32, f32), fog: f32, (diffuse, specular): (Rgba, Rgba), sets: [Read; STAGES]) -> Self {
        let mut made = [0.0; COUNT];
        let planar = sets.into_iter().flat_map(|[u, v, q, _, _]| [u, v, q]);
        let thirds = sets.into_iter().map(|[_, _, _, third, _]| third);
        let fourths = sets.into_iter().map(|[_, _, _, _, fourth]| fourth);
        let parts = [z, rhw].into_iter().chain(diffuse).chain(specular).chain(planar).chain(thirds).chain(fourths).chain([fog]);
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
    pub(super) fn spread_over(mut self, [u, v]: [f32; 2]) -> Self {
        for (place, value) in self.0.iter_mut().skip(SETS).zip([[u, v, 1.0]; STAGES].into_iter().flatten()) {
            *place = value;
        }
        self
    }

    /// 巻く向きの印 `wraps` (段ごとの D3DRS_WRAP0 の語) のある座標を、形の一つ目の頂点 `first` の座標の近くへ動かした一揃い。
    ///
    /// # 契約
    /// - 後: 差が半分を越える座標だけ、近づく向きへ 1 動く。二度は動かない @test(sake::guests d3d8light::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    pub(super) fn wound(mut self, first: &Self, wraps: &[u32; STAGES]) -> Self {
        let sets = self.0.iter_mut().skip(SETS).zip(first.0.iter().skip(SETS));
        let lanes = wraps.iter().flat_map(|wrap| [wrap & 1, wrap & 2, 0]);
        for ((value, first), wraps) in sets.zip(lanes) {
            let far = *value - first;
            if wraps != 0 && far > 0.5 {
                *value -= 1.0;
            } else if wraps != 0 && far < -0.5 {
                *value += 1.0;
            }
        }
        self
    }

    /// 二つの一揃いの、同じ値どうしの `join`。
    ///
    /// # 契約
    /// - 後: 値ごとの答え @test(sake::guests d3d8scene::the_default_host_matches_windows)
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
    pub(super) const fn depth(&self) -> T {
        let [z, ..] = self.0;
        z
    }

    /// 同次の座標の逆数。
    ///
    /// # 契約
    /// - 後: 作るときに渡した値 @kani(fixed3d_values)
    pub(super) const fn rhw(&self) -> T {
        let [_, rhw, ..] = self.0;
        rhw
    }

    /// 色。
    ///
    /// # 契約
    /// - 後: 作るときに渡した値 @kani(fixed3d_values)
    pub(super) const fn diffuse(&self) -> Rgba<T> {
        let [_, _, red, green, blue, alpha, ..] = self.0;
        [red, green, blue, alpha]
    }

    /// 反射の色。
    ///
    /// # 契約
    /// - 後: 作るときに渡した値 @kani(fixed3d_values)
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
    pub(super) fn coordinates_of(&self, stage: usize) -> [T; 3] {
        let sets = self.0.get(SETS..THIRDS).map(|values| values.as_chunks::<3>().0);
        sets.and_then(|sets| sets.get(stage)).copied().absent_default(Absent::PastEnd)
    }

    /// 段 `stage` の座標の三つ目の成分。
    ///
    /// # 契約
    /// - 後: 作るときに渡した値。無い段は既定の値 @kani(fixed3d_values)
    ///
    /// 篩型で絞らない: 段の番号はどの値でも (無ければ既定の値)
    pub(super) fn third_of(&self, stage: usize) -> T {
        let thirds = self.0.get(THIRDS..).and_then(<[T]>::first_chunk::<STAGES>);
        thirds.and_then(|thirds| thirds.get(stage)).copied().absent_default(Absent::PastEnd)
    }

    /// 段 `stage` の座標の四つ目の成分。
    ///
    /// # 契約
    /// - 後: 作るときに渡した値。無い段は既定の値 @kani(fixed3d_values)
    ///
    /// 篩型で絞らない: 段の番号はどの値でも (無ければ既定の値)
    pub(super) fn fourth_of(&self, stage: usize) -> T {
        let fourths = self.0.get(FOURTHS..).and_then(<[T]>::first_chunk::<STAGES>);
        fourths.and_then(|fourths| fourths.get(stage)).copied().absent_default(Absent::PastEnd)
    }

    /// 霧の掛からない割合。
    ///
    /// # 契約
    /// - 後: 作るときに渡した値 @kani(fixed3d_values)
    pub(super) const fn fog(&self) -> T {
        let [.., fog] = self.0;
        fog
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
    /// 次の頂点への辺が、切る前の三角形の辺か。
    pub(super) edge: bool,
}

impl Vertex {
    /// 切り取りの空間の頂点 `corner` を、画面 `view` に置いた頂点。`shift` は左上の端に足す値。
    ///
    /// # 契約
    /// - 後: 奥行と同次の座標の逆数も、位置から作り直した頂点 (D3D8.CLIP.DEPTH) @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    pub(super) fn cornered(Corner { place, values, edge }: Corner<[f32; 4]>, view: &View, shift: f32) -> Self {
        let [_, _, z, w] = place;
        let rhw = 1.0 / w;
        Vertex { place: view.screen(place, rhw, shift), values: values.set_at(view.depth(z, rhw), rhw), clip: Some(place), size: PointSize { raw: 1.0, drawn: 1.0 }, cut: false, edge }
    }

    /// 頂点シェーダーの出力 `made` の頂点。位置は切り取りの空間の値で、固定の計算の変換は掛けない。
    ///
    /// # 契約
    /// - 後: 色は 0 から 1 で止めて 8 ビットへ丸めた値で、書いていない色は白、反射の色は 0、反射の色のアルファと書いていない霧の割合は 0。段の座標は段の読む組の出力 @test(sake::guests d3d8vsdraw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どの値でも
    pub(super) fn shaded(made: &Shaded, view: &View, points: &PointRule, stages: &[Stage<'_>; STAGES]) -> Self {
        let Shaded { position, size, diffuse, specular, fog, coordinates } = made;
        let [_, _, z, w] = *position;
        let rhw = 1.0 / w;
        let held = |given: Option<Rgba>, unwritten: Rgba| given.map(|given| given.map(|value| share(byte(value)))).absent(Absent::Windows("d3d8vsdraw"), unwritten);
        // 段の読む反射の色のアルファは、シェーダーが何を書いても 0。
        let [red, green, blue, _] = held(*specular, [0.0; 4]);
        let sets = stages.each_ref().map(|stage| stage.coordinates.shaded(coordinates));
        let values = Values::new((view.depth(z, rhw), rhw), fog.map(bounded).absent(Absent::Windows("d3d8vsdraw"), 0.0), (held(*diffuse, [1.0; 4]), [red, green, blue, 0.0]), sets);
        Vertex { place: view.screen(*position, rhw, 0.0), values, clip: Some(*position), size: points.size(*size, None), cut: false, edge: true }
    }

    /// ビューポート `view` の外か。
    ///
    /// # 契約
    /// - 後: 変換する頂点なら切り取りの空間のどれかの面の外、変換した頂点なら端の外 @test(sake::guests d3d8scene::the_default_host_matches_windows)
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
    pub(super) fn passes(&self, side: Side, view: &View) -> bool {
        let ([x, y], [width, height]) = (self.place, [view.width, view.height].map(f32::from));
        match (self.clip, side) {
            (Some(place), side) => side.beyond(place) < 0.0,
            (None, Side::Left) => x < -0.5,
            (None, Side::Right) => x > width - 0.5,
            (None, Side::Top) => y < -0.5,
            (None, Side::Bottom) => y > height - 0.5,
            (None, Side::Near | Side::Far | Side::Plane(_)) => false,
        }
    }

    /// 切り始める頂点を選ぶ、左からの順の値。
    ///
    /// # 契約
    /// - 後: 画面の横と縦の位置。前の形で切った頂点は、切り取りの空間の (同次の座標を掛けた) 横の位置 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn left(&self, view: &View) -> [f32; 2] {
        let [x, y] = self.place;
        match self.clip {
            _ if !self.cut => [x, y],
            Some([x, _, _, _]) => [x, y],
            None => [(x / (f32::from(view.width) / 2.0) - 1.0) / self.values.rhw(), y],
        }
    }
}

/// ビューポート。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// 左。
    pub x: u16,
    /// 上。
    pub y: u16,
    /// 幅。
    pub width: u16,
    /// 高さ。
    pub height: u16,
    /// 手前の奥行。
    pub near: f32,
    /// 奥の奥行。
    pub far: f32,
}

/// 点の大きさの決め方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointRule {
    /// D3DRS_POINTSIZE。
    pub size: f32,
    /// D3DRS_POINTSIZE_MIN と D3DRS_POINTSIZE_MAX。
    pub range: [f32; 2],
    /// D3DRS_POINTSCALEENABLE なら、D3DRS_POINTSCALE_A・B・C。
    pub scale: Option<[f32; 3]>,
    /// 点の四角にテクスチャの全体を張るか (D3DRS_POINTSPRITEENABLE)。
    pub sprite: bool,
}

impl PointRule {
    /// 大きさ `size` (無ければ状態の値) の点の大きさ。`seen` は、変換する頂点のカメラからの隔たりと、ビューポートの高さ。
    ///
    /// # 契約
    /// - 後: 変換する頂点だけを隔たりで縮め、大きい端、小さい端の順に止める @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    fn size(&self, size: Option<f32>, seen: Option<(f32, f32)>) -> PointSize {
        let size = size.absent(Absent::Omitted, self.size);
        let shrink = |[a, b, c]: [f32; 3], (far, height): (f32, f32)| height * size * (1.0 / (a + b * far + c * far * far)).sqrt();
        let raw = self.scale.zip(seen).map(|(scale, seen)| shrink(scale, seen)).absent(Absent::Omitted, size);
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
    /// 行列の積。
    frames: Frames,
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
    pub(super) fn new(layout: Layout, space: &'a Space, view: View, points: PointRule, stages: &'a [Stage<'a>; STAGES]) -> Self {
        let stray = Stray::of(stages.iter().map_while(|stage| stage.is_on().then_some(stage.coordinates)), layout.sets);
        Placer { layout, space, frames: space.frames(), view, points, stages, stray }
    }

    /// バイト `raw` の頂点。
    ///
    /// # 契約
    /// - 拒む: 頂点のバイトが足りなければ `None`
    /// - 後: 画面に置いた頂点。無い色は白、無い反射の色は 0 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: バイトはどの値でも (足りなければ拒む)
    pub(super) fn vertex(&self, raw: &[u8]) -> Option<Vertex> {
        let words: Vec<u32> = raw.as_chunks::<4>().0.iter().map(|bytes| u32::from_le_bytes(*bytes)).collect();
        let Raw { place, rhw, weights, normal, size, diffuse, specular, sets } = self.layout.read(&words)?;
        let ([x, y, z], size) = (place.map(f32::from_bits), size.map(f32::from_bits));
        let (diffuse, specular) = (color(diffuse.absent(Absent::Omitted, u32::MAX)), color(specular.absent(Absent::Omitted, 0)));
        let [_, _, _, own] = specular;
        if let Some(rhw) = rhw.map(f32::from_bits) {
            let mut held = sets.iter();
            let sets = self.stages.each_ref().map(|stage| stage.coordinates.placed(held.next().is_some(), &sets));
            let (left, top) = (f32::from(self.view.x), f32::from(self.view.y));
            return Some(Vertex { place: [x - left, y - top], values: Values::new((z, rhw), own, (diffuse, specular), sets), clip: None, size: self.points.size(size, None), cut: false, edge: true });
        }
        let Seat { camera, clip, normal } = self.space.seat(&self.frames, [x, y, z], weights, normal.map(|normal| normal.map(f32::from_bits)));
        let seen = Seen { place: camera, normal, local: self.space.local };
        let sets = self.stages.each_ref().map(|Stage { coordinates, .. }| {
            if coordinates.strays(self.layout.sets) { self.stray.read(&place, &sets, &seen) } else { coordinates.made(&sets, &seen) }
        });
        let [_, _, depth, w] = clip;
        let rhw = 1.0 / w;
        let [ex, ey, ez, _] = camera;
        let far = (ex * ex + ey * ey + ez * ez).sqrt();
        let (diffuse, specular) = self.space.light.as_ref().map(|light| light.lit(&seen, (diffuse, specular))).absent(Absent::Omitted, (diffuse, specular));
        let fog = self.space.haze.map(|haze| haze.clear(ez, far)).absent(Absent::Omitted, own);
        Some(Vertex {
            place: self.view.screen(clip, rhw, 0.0),
            values: Values::new((self.view.depth(depth, rhw), rhw), fog, (diffuse, specular), sets),
            clip: Some(clip),
            size: self.points.size(size, Some((far, f32::from(self.view.height)))),
            cut: false,
            edge: true,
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
    pub(super) fn depth(&self, z: f32, rhw: f32) -> f32 {
        self.near + (z * rhw) * (self.far - self.near)
    }

    /// 切り取りの空間の位置 `clip` (`rhw` は w の逆数) の、画面の位置。`shift` は左上の端に足す値。
    ///
    /// # 契約
    /// - 後: 単精度で、中央に、中央からの割合と半分の大きさの積を足した位置 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    pub(super) fn screen(&self, [x, y, _, _]: [f32; 4], rhw: f32, shift: f32) -> [f32; 2] {
        let [across, down] = [self.width, self.height].map(|size| f32::from(size) / 2.0);
        let (middle, center) = (f32::from(self.x) + shift + across, f32::from(self.y) + shift + down);
        [x * rhw * across + middle, center - y * rhw * down]
    }
}
