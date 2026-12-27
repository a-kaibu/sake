//! ゲストのメモリの画像を面へ描く (glDrawPixels・glBitmap、kikizake の opengl の draw-*・pixel-zoom・bitmap-*、Windows 実機)。

use sake_geom::Point;
use core::ops::Range;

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
    limits: (u32, u32),
}

impl Axis {
    /// 画像の画素 `at` の覆う窓の列や行。
    ///
    /// # 契約
    /// - 後: 中心が画素の二つの端の間にある、書いてよい範囲の中の続き @test(zoomed_pixels_cover_the_centers)
    #[must_use]
    pub fn cells(&self, at: u32) -> Range<u32> {
        let (low, high) = self.limits;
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
        let (low, high) = self.limits;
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
            across: Axis { origin: origin(x), zoom: zoom_x, upper: depth, limits: (bounds.left, bounds.right) },
            up: Axis { origin: origin(y), zoom: zoom_y, upper: true, limits: (bounds.bottom, bounds.top) },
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
    pub fn new(frame: &'a mut crate::frame::Frame, groups: &'a Groups, cloths: [Option<Cloth<'a>>; 2]) -> Brush<'a> {
        let indexed = indexed(frame.format());
        let mut raster = groups.current.raster;
        // 単位 1 だけを貼るなら、その座標を使う。
        if matches!(cloths.each_ref().map(Option::is_some), [false, true]) {
            raster.coords = raster.second;
        }
        let [cloth, over] = crate::context::Context::layered(cloths);
        let mut pen = Pen::new(frame, groups, cloth);
        pen.cover(over);
        pen.lay(|| Sheeted::still(groups.current.raster.second));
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
        let worn = Worn { coords: Coords::still(self.raster.coords), left: fogged.then(|| groups.fog.factor(self.raster.eye)) };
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
        let color = if self.pen.cloth().is_none_or(Cloth::leaves) && self.pen.over().is_none_or(Cloth::leaves) && !self.indexed { self.raster.fogged(self.pen.groups(), self.raster.color, false) } else { self.raster.worn_color() };
        for (x, at) in across.zip(usize::from(bit)..) {
            if bytes.get(at / 8).is_some_and(|byte| byte & store.bit(at) != 0) {
                self.put(Paint::Color(color), stamp.across.cells(x), rows.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use sake_geom::Point;
    use crate::frame::scene;
    use sake_geom::Size;
    use super::{Axis, Brush, Paint, Stamp};
    use crate::enable::Cap;
    use crate::format::{Kind, Number};
    use crate::frame::{Bounds, Plane};
    use crate::image::{Element, Image, Packing, PixelFormat};
    use crate::maps::Maps;
    use crate::pixel::{Store, Transfer};
    
    use crate::transfer::Change;

    const WINDOW: Bounds = Bounds { left: 0, right: 16, bottom: 0, top: 16 };

    #[test]
    fn zoomed_pixels_cover_the_centers() {
        let stamp = Stamp::new([1.5, 1.5], [2.0, 3.0], false, WINDOW);
        assert_eq!([0, 1, 9].map(|at| stamp.across.cells(at)), [1..3, 3..5, 16..16]);
        assert_eq!([0, 1].map(|at| stamp.up.cells(at)), [2..5, 5..8]);
        let depth = Stamp::new([1.5, 1.5], [2.0, 3.0], true, WINDOW);
        assert_eq!(depth.across.cells(0), 2..4);
        let back = Stamp::new([4.0, 4.0], [-1.5, 0.25], false, WINDOW);
        assert_eq!([0, 1, 2].map(|at| back.across.cells(at)), [2..4, 1..2, 0..1]);
        assert_eq!([0, 1, 2, 3].map(|at| back.up.cells(at).len()), [0, 1, 0, 0]);
    }

    #[test]
    fn plain_images_start_at_the_nearest_pixel() {
        let stamp = Stamp::new([1.5, -0.5], [1.0, 1.0], false, WINDOW);
        assert_eq!((stamp.across.cells(0), stamp.up.cells(0)), (2..3, 0..1));
        assert_eq!(Stamp::plain(Point { x: -2, y: 3 }, WINDOW).across.cells(2), 0..1);
    }

    #[test]
    fn only_the_pixels_near_the_limits_are_read() {
        for (origin, zoom) in [(-20.3, 0.7), (40.0, -1.3), (3.0, 1.0), (0.5, 0.01), (2.0, 9.0), (1.0, 0.0)] {
            let axis = Axis { origin, zoom, upper: true, limits: (2, 9) };
            let reach = axis.reach(3000);
            assert!((0..3000).all(|at| reach.contains(&at) || axis.cells(at).is_empty()), "{origin} {zoom}");
            assert!(reach.end <= 3000);
        }
    }

    #[test]
    fn elements_become_paints() {
        let (transfer, maps, store) = (Transfer { index_offset: 2, ..Transfer::START }, Maps::default(), Store::START);
        let change = Change { transfer: &transfer, maps: &maps };
        let made = |format, packing, kind, bytes: &[u8]| change.paints(&Image { width: 2, height: 1, format, packing }, &store, kind, bytes, 0, 2);
        let byte = Packing::Elements(Element::UnsignedByte);
        assert_eq!(made(PixelFormat::LuminanceAlpha, byte, Kind::Rgb, &[255, 0, 0, 255]), [Paint::Color([1.0, 1.0, 1.0, 0.0]), Paint::Color([0.0, 0.0, 0.0, 1.0])]);
        assert_eq!(made(PixelFormat::Bgra, byte, Kind::Rgb, &[255, 0, 0, 0]), [Paint::Color([0.0, 0.0, 1.0, 0.0])]);
        assert_eq!(made(PixelFormat::ColorIndex, byte, Kind::Index, &[7]), [Paint::Color([9.0, 0.0, 0.0, 0.0])]);
        assert_eq!(made(PixelFormat::StencilIndex, byte, Kind::Rgb, &[255]), [Paint::Stencil(1)]);
        assert_eq!(made(PixelFormat::DepthComponent, byte, Kind::Rgb, &[255]), [Paint::Depth(1 << 32)]);
        assert_eq!(made(PixelFormat::StencilIndex, Packing::Bits, Kind::Rgb, &[0x40]), [Paint::Stencil(2), Paint::Stencil(3)]);
        assert_eq!(made(PixelFormat::ColorIndex, Packing::Bits, Kind::Rgb, &[0x40]), [Paint::Color([0.0; 4]); 2]);
    }

    #[test]
    fn paints_land_on_their_cells() {
        let format = Number::new(1).unwrap().format();
        let (mut frame, mut groups) = scene(format, Size { width: 4, height: 2 });
        groups.current.raster.color = [0.0, 0.0, 1.0, 1.0];
        let stamp = Stamp::new([1.0, 0.0], [2.0, 1.0], false, frame.bounds());
        let mut brush = Brush::new(&mut frame, &groups, [None, None]);
        brush.row(&stamp, 0, &[Paint::Color([1.0, 0.0, 0.0, 1.0]), Paint::Depth(5), Paint::Stencil(9)], 0..1);
        brush.put(Paint::Stencil(9), 0..1, 1..2);
        assert_eq!(frame.line(Plane::Front, 0), [0, 0x00ff_0000, 0x00ff_0000, 0x0000_00ff]);
        assert_eq!((frame.stencil_at(4), frame.stencil_at(0)), (9, 0));
        groups.enables.switch(Cap::Fog, true);
        groups.current.raster.eye = 1000.0;
        Brush::new(&mut frame, &groups, [None, None]).put(Paint::Color([1.0; 4]), 1..2, 0..1);
        assert_eq!(frame.line(Plane::Front, 0), [0, 0x00ff_ffff, 0x00ff_0000, 0x0000_00ff], "テクスチャの無い画像には霧を掛けない");
        let mut brush = Brush::new(&mut frame, &groups, [None, None]);
        brush.raster.color = [1.0; 4];
        brush.bits(&Stamp::plain(Point { x: 1, y: 0 }, Bounds { left: 0, right: 4, bottom: 0, top: 1 }), &Store::START, 0..1, (&[0x80], 0), 0..1);
        assert_eq!(frame.line(Plane::Front, 0), [0, 0, 0x00ff_0000, 0x0000_00ff], "ビットマップには掛ける");
    }

    #[test]
    fn set_bits_take_the_raster_color() {
        let format = Number::new(1).unwrap().format();
        let (mut frame, groups) = scene(format, Size { width: 4, height: 1 });
        let stamp = Stamp::plain(Point { x: -1, y: 0 }, frame.bounds());
        Brush::new(&mut frame, &groups, [None, None]).bits(&stamp, &Store::START, 1..5, (&[0b0010_1000], 1), 0..1);
        assert_eq!(frame.line(Plane::Front, 0), [0, 0x00ff_ffff, 0, 0x00ff_ffff]);
    }
}

#[cfg(test)]
/// 乱数の入力で性質を確かめる。
mod random {
    use sake_geom::Size;
    use proptest::prelude::*;

    use super::{Axis, Paint};
    use crate::format::{Kind, Number};
    use crate::image::{Element, Image, Packing, PixelFormat};
    use crate::context::Context;
    use crate::pixel::Store;

    fn axes() -> impl Strategy<Value = Axis> {
        (-40.0f64..40.0, prop_oneof![Just(0.0), -4.0f64..4.0], any::<bool>(), 0u32..16, 0u32..16).prop_map(|(origin, zoom, upper, low, more)| Axis { origin, zoom, upper, limits: (low, low.saturating_add(more)) })
    }

    fn image(format: PixelFormat, width: usize) -> Image {
        Image { width: u32::try_from(width).unwrap(), height: 1, format, packing: Packing::Elements(Element::UnsignedByte) }
    }

    proptest! {
        #[test]
        fn pixels_stay_in_the_limits_and_the_reach(axis in axes(), size in 0u32..48) {
            let (low, high) = axis.limits;
            let reach = axis.reach(size);
            for at in 0..size {
                let cells = axis.cells(at);
                prop_assert!(cells.is_empty() || (cells.start >= low && cells.end <= high));
                prop_assert!(reach.contains(&at) || cells.is_empty());
            }
        }

        #[test]
        fn byte_colors_become_texels(pixels in proptest::collection::vec(any::<[u8; 4]>(), 1..8)) {
            let context = Context::new(Number::new(1).unwrap().format(), Size { width: 8, height: 8 });
            let bytes: Vec<u8> = pixels.iter().flatten().copied().collect();
            let count = u32::try_from(pixels.len()).unwrap();
            let texels = context.change().texels(&image(PixelFormat::Rgba, pixels.len()), &Store::START, &bytes, 0, count);
            prop_assert_eq!(texels.len(), pixels.len());
            for (texel, pixel) in texels.iter().zip(&pixels) {
                for (part, byte) in texel.iter().zip(pixel) {
                    prop_assert!((part - f32::from(*byte) / 255.0).abs() < 1e-6);
                }
            }
        }

        #[test]
        fn stencil_bytes_are_painted_as_given(bytes in proptest::collection::vec(any::<u8>(), 1..16)) {
            let context = Context::new(Number::new(1).unwrap().format(), Size { width: 8, height: 8 });
            let count = u32::try_from(bytes.len()).unwrap();
            let paints = context.change().paints(&image(PixelFormat::StencilIndex, bytes.len()), &Store::START, Kind::Rgba, &bytes, 0, count);
            prop_assert_eq!(paints, bytes.iter().map(|byte| Paint::Stencil(*byte)).collect::<Vec<_>>());
        }
    }
}
