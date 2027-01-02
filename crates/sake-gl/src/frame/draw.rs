//! ゲストのメモリの画像を面へ描く (glDrawPixels・glBitmap、kikizake の opengl の draw-*・pixel-zoom・bitmap-*、Windows 実機)。

use sake_num::{Absent, OrAbsent};
use sake_geom::Point;
use core::ops::Range;

use crate::state::unit_coords;
use crate::shape::loom::Sheeted;
use crate::enable::Cap;
use crate::frame::pen::{Distance, Fragment, Pen, Rounding, Figure};
use crate::frame::{Bounds, indexed};
use crate::image::{Image, Packing, Part, PixelFormat, words};
use crate::format::Kind;
use crate::number::{index_word, narrow, wide, word};
use crate::pixel::Store;
use crate::raster::Raster;
use crate::state::Groups;
use crate::texture::cloth::{Cloth, Coords, Worn};
use crate::texture::Cloths;
use crate::transfer::Change;

/// 画像の一つの向き (横か縦) の、画素から窓の列や行への当て方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    /// 画像の初めの画素の端の、窓の座標。
    origin: f64,
    /// 一画素の窓での大きさ。負なら逆向き。
    zoom: f64,
    /// 窓の画素の中心が端にちょうど乗るとき、大きい方の端に入れるか。
    upper: bool,
    /// 書いてよい窓の範囲。
    limits: sake_geom::Size<u32>,
}

impl Axis {
    /// 画像の画素 `at` の覆う窓の列や行。
    ///
    /// # 契約
    /// - 後: 中心が画素の二つの端の間にある、書いてよい範囲の中の続き @test(zoomed_pixels_cover_the_centers)
    #[must_use]
    pub fn cells(&self, at: u32) -> Range<u32> {
        let sake_geom::Size { width: low, height: high } = self.limits;
        let place = |at: f64| self.origin + self.zoom * at;
        let (from, to) = (place(f64::from(at)), place(f64::from(at) + 1.0));
        let first = |edge: f64| {
            let center = edge - 0.5;
            let whole = if self.upper { center.floor() + 1.0 } else { center.ceil() };
            word(wide(whole.clamp(f64::from(low), f64::from(high))))
        };
        first(from.min(to))..first(from.max(to))
    }

    /// 大きさ `size` の画像の、書いてよい範囲を覆いうる画素の続き。
    ///
    /// # 契約
    /// - 後: 続きの外の画素の [`Axis::cells`] は空 @test(only_the_pixels_near_the_limits_are_read)
    #[must_use]
    pub fn reach(&self, size: u32) -> Range<u32> {
        let sake_geom::Size { width: low, height: high } = self.limits;
        if low >= high || self.zoom == 0.0 {
            return 0..0;
        }
        let at = |edge: u32| (f64::from(edge) - self.origin) / self.zoom;
        let (one, other) = (at(low), at(high));
        // 割り算の丸めの分だけ、両側に一画素ずつ広げる。
        let held = |value: f64| word(wide(value.clamp(0.0, f64::from(size))));
        held(one.min(other).floor() - 1.0)..held(one.max(other).ceil() + 1.0)
    }
}

/// 画像の置き方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stamp {
    /// 横。
    pub across: Axis,
    /// 縦。
    pub up: Axis,
}

impl Stamp {
    /// ラスタの位置 `at` から、倍率 `zoom` で置く画像。`depth` は奥行きの画像か。
    ///
    /// # 契約
    /// - 後: 等倍なら四捨五入した位置から、そうでなければ位置そのままから置く。縦と、奥行きの画像の横は、端に乗った中心を大きい方の端に入れる @test(zoomed_pixels_cover_the_centers) @test(plain_images_start_at_the_nearest_pixel)
    #[must_use]
    pub fn new([x, y]: [f64; 2], zoom: [f32; 2], depth: bool, bounds: Bounds) -> Stamp {
        let plain = zoom == [1.0, 1.0];
        let origin = |at: f64| if plain { (at + 0.5).floor() } else { at };
        let [zoom_x, zoom_y] = zoom.map(f64::from);
        Stamp {
            across: Axis { origin: origin(x), zoom: zoom_x, upper: depth, limits: sake_geom::Size { width: bounds.left, height: bounds.right } },
            up: Axis { origin: origin(y), zoom: zoom_y, upper: true, limits: sake_geom::Size { width: bounds.bottom, height: bounds.top } },
        }
    }

    /// ビットの画像 (glBitmap) を、左下の画素が (x, y) になるように置く。
    ///
    /// # 契約
    /// - 後: 倍率の掛からない置き方 @test(plain_images_start_at_the_nearest_pixel)
    #[must_use]
    pub fn plain(Point { x, y }: Point<i32>, bounds: Bounds) -> Stamp {
        Stamp::new([f64::from(x), f64::from(y)], [1.0, 1.0], false, bounds)
    }
}

/// 画像の一画素の描くもの。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    /// 色 (番号の面では初めの値が番号)。
    Color([f32; 4]),
    /// 奥行きの固定小数点。
    Depth(u64),
    /// ステンシルの値。
    Stencil(u8),
}

/// ステンシルの面に書く値。
///
/// # 契約
/// - 後: 整数にした値の下の 8 ビット @test(elements_become_paints)
pub(crate) const fn stencil_byte(value: f64) -> u8 {
    let [low, ..] = index_word(value).to_le_bytes();
    low
}

/// 一画素が一ビットの画像の、行のバイト `bytes` の `bit` 番目からの `count` 個の値 (0 か 1)。
///
/// # 契約
/// - 後: 並び `store` のビットの順の値。バイトの足りない所で終わる @test(elements_become_paints)
fn bit_values<'a>(store: &'a Store, bytes: &'a [u8], bit: u8, count: u32) -> impl Iterator<Item = f64> + 'a {
    (0..count).zip(usize::from(bit)..).map_while(move |(_, at)| Some(f64::from(u8::from(bytes.get(at / 8)? & store.bit(at) != 0))))
}

impl Change<'_> {
    /// 画像 `image` の一行のバイト `bytes` の、テクスチャの色。`bit` と `count` は [`Change::paints`] と同じ。
    ///
    /// # 契約
    /// - 後: 左からの `count` 個の色。番号は、単精度でずらしてから番号の表を引く @test(sake-gl texture::upload::tests::images_are_kept_as_their_format) @test(sake::guests gltexel::the_default_host_matches_windows)
    #[must_use]
    pub fn texels(&self, image: &Image, store: &Store, bytes: &[u8], bit: u8, count: u32) -> Vec<[f32; 4]> {
        if let (Packing::Elements(element), PixelFormat::ColorIndex) = (image.packing, image.format) {
            let number = |word| f64::from(narrow(self.shifted(f64::from(narrow(element.number(word))))));
            return words(bytes, element, store.swap).into_iter().map(|word| self.maps.color(number(word))).collect();
        }
        let color = |paint| match paint {
            Paint::Color(color) => Some(color),
            Paint::Depth(_) | Paint::Stencil(_) => None,
        };
        self.paints(image, store, Kind::Rgba, bytes, bit, count).into_iter().filter_map(color).collect()
    }

    /// 番号の画像 `image` の一行のバイト `bytes` の、番号のテクスチャへ入れる番号。`bit` と `count` は [`Change::paints`] と同じ。
    ///
    /// # 契約
    /// - 後: ずらして番号の表を引いた番号の語。色の画像は空 @test(sake-gl texture::palette::tests::images_of_indices_keep_their_low_bits) @test(sake::guests glpalidx::the_default_host_matches_windows)
    #[must_use]
    pub fn indices(&self, image: &Image, store: &Store, bytes: &[u8], bit: u8, count: u32) -> Vec<u32> {
        match (image.packing, image.format) {
            (Packing::Elements(element), PixelFormat::ColorIndex) => words(bytes, element, store.swap).into_iter().map(|word| index_word(self.index(f64::from(narrow(element.number(word)))))).collect(),
            (Packing::Bits, PixelFormat::ColorIndex) => bit_values(store, bytes, bit, count).map(|value| index_word(self.index(value))).collect(),
            (Packing::Elements(_) | Packing::Bits, _) => Vec::new(),
        }
    }

    /// 画像 `image` の一行の一部のバイト `bytes` の画素。`bit` は一画素が一ビットの画像の、初めの画素の位置、`count` は画素の数、
    /// `kind` は面の色の種類。
    ///
    /// # 契約
    /// - 後: 左からの `count` 個の描くもの (バイトが足りなければ、ある分だけ) @test(elements_become_paints)
    #[must_use]
    pub fn paints(&self, image: &Image, store: &Store, kind: Kind, bytes: &[u8], bit: u8, count: u32) -> Vec<Paint> {
        let of_index = |value: f64| Paint::Color(if kind == Kind::Index { [narrow(self.index(value)), 0.0, 0.0, 0.0] } else { self.color_of_index(value) });
        match (image.packing, image.format) {
            (Packing::Bits, format) => {
                bit_values(store, bytes, bit, count).map(|value| if format == PixelFormat::StencilIndex { Paint::Stencil(stencil_byte(self.stencil(value))) } else { of_index(value) }).collect()
            }
            (Packing::Elements(element), PixelFormat::ColorIndex) => words(bytes, element, store.swap).into_iter().map(|word| of_index(element.number(word))).collect(),
            (Packing::Elements(element), PixelFormat::StencilIndex) => {
                words(bytes, element, store.swap).into_iter().map(|word| Paint::Stencil(stencil_byte(self.stencil(f64::from(narrow(element.number(word))))))).collect()
            }
            (Packing::Elements(element), PixelFormat::DepthComponent) => words(bytes, element, store.swap).into_iter().map(|word| Paint::Depth(element.depth(word, self.transfer.depth))).collect(),
            (Packing::Elements(element), format) => {
                let parts = format.parts();
                let mut elements = words(bytes, element, store.swap).into_iter().map(|word| element.component(word));
                let mut made = Vec::new();
                while let Some(first) = elements.next() {
                    let mut color = [0.0, 0.0, 0.0, 1.0];
                    for (part, value) in parts.iter().zip(core::iter::once(first).chain(elements.by_ref())) {
                        let [red, green, blue, alpha] = &mut color;
                        match part {
                            Part::Red => *red = value,
                            Part::Green => *green = value,
                            Part::Blue => *blue = value,
                            Part::Alpha => *alpha = value,
                            Part::Luminance => [*red, *green, *blue] = [value; 3],
                            Part::Depth | Part::Stencil | Part::Index => {}
                        }
                    }
                    made.push(Paint::Color((if kind == Kind::Index { color } else { self.color(color) }).map(narrow)));
                }
                made
            }
        }
    }
}

/// 画像の画素を、ラスタの位置の色と奥行きと霧で描くもの。
#[derive(Debug)]
pub struct Brush<'a> {
    /// 面へ書くもの。
    pen: Pen<'a>,
    /// ラスタの位置。
    raster: Raster,
    /// 色の番号の面か。
    indexed: bool,
}

impl<'a> Brush<'a> {
    /// 状態 `groups` で面 `frame` へ、`cloth` を貼って描くもの。
    ///
    /// # 契約
    /// - 後: 今のラスタの位置で描く @test(paints_land_on_their_cells)
    #[must_use]
    pub fn new(frame: &'a mut crate::frame::Frame, groups: &'a Groups, cloths: Cloths<'a>) -> Brush<'a> {
        let indexed = indexed(frame.format());
        let raster = groups.current.raster;
        let mut cloths = cloths.into_iter();
        let mut pen = Pen::new(frame, groups, cloths.next());
        pen.cover(cloths);
        pen.lay(|unit| Sheeted::still(unit_coords(&raster.coords, unit)));
        Brush { pen, raster, indexed }
    }

    /// 画像の画素 `paint` を、窓の列 `columns` と行 `rows` の全ての画素に描く。
    ///
    /// # 契約
    /// - 後: 色の画像はラスタの奥行き、奥行きの画像はラスタの色で検査を通し、ステンシルの画像は値だけを書く @test(paints_land_on_their_cells)
    #[flux_rs::spec(fn(&mut Self, Paint, Range<u32>, Range<u32>))]
    pub fn put(&mut self, paint: Paint, columns: Range<u32>, rows: Range<u32>) {
        let groups = self.pen.groups();
        let [_, _, near] = self.raster.window(0);
        let (color, distance) = match paint {
            Paint::Color(color) => (color, Distance::Window(narrow(near))),
            Paint::Depth(depth) => (self.raster.worn_color(), Distance::Fixed(depth)),
            Paint::Stencil(value) => {
                for y in rows {
                    for x in columns.clone() {
                        self.pen.put_stencil(x, y, value);
                    }
                }
                return;
            }
        };
        let fogged = groups.enables.has(Cap::Fog);
        // GDI Generic は、テクスチャの無い色の画像に霧を掛けない。
        let color = if self.pen.cloth().is_none() && self.indexed { self.raster.fogged(groups, color, true) } else { color };
        let worn = Worn { coords: Coords::still(unit_coords(&self.raster.coords, self.pen.cloth().map(|cloth| cloth.unit).absent(Absent::Unset, 0))), left: fogged.then(|| groups.fog.factor(self.raster.eye)) };
        for y in rows {
            for x in columns.clone() {
                self.pen.put_on(&Fragment { x, y, color, distance, rounding: Rounding::Image, figure: Figure::Image }, Some(&worn));
            }
        }
    }

    /// 画像の行の一部 `paints` (初めの画素は `first`) を、置き方 `stamp` で窓の行 `rows` に描く。
    ///
    /// # 契約
    /// - 後: 画素ごとの [`Axis::cells`] の列に描く @test(paints_land_on_their_cells)
    #[flux_rs::spec(fn(&mut Self, &Stamp, u32, &[Paint], Range<u32>))]
    pub fn row(&mut self, stamp: &Stamp, first: u32, paints: &[Paint], rows: Range<u32>) {
        for (paint, at) in paints.iter().zip(first..) {
            self.put(*paint, stamp.across.cells(at), rows.clone());
        }
    }

    /// ビットの画像の行の一部を、ラスタの色で窓の行 `rows` に描く (glBitmap)。
    ///
    /// # 契約
    /// - 後: 立っているビットの画素だけに描く @test(set_bits_take_the_raster_color)
    #[flux_rs::spec(fn(&mut Self, &Stamp, &Store, Range<u32>, (&[u8], u8), Range<u32>))]
    pub fn bits(&mut self, stamp: &Stamp, store: &Store, across: Range<u32>, (bytes, bit): (&[u8], u8), rows: Range<u32>) {
        // 番号の面の霧は [`Brush::put`] が掛ける。
        let color = if self.pen.cloth().is_none_or(Cloth::leaves) && self.pen.over().all(Cloth::leaves) && !self.indexed { self.raster.fogged(self.pen.groups(), self.raster.color, false) } else { self.raster.worn_color() };
        for (x, at) in across.zip(usize::from(bit)..) {
            if bytes.get(at / 8).is_some_and(|byte| byte & store.bit(at) != 0) {
                self.put(Paint::Color(color), stamp.across.cells(x), rows.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
/// 乱数の入力で性質を確かめる。
mod random;
