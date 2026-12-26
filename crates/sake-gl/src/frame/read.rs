//! 面の画素をゲストのメモリの並びにする (glReadPixels、kikizake の opengl の read-*・depth-types-*・ci-types-*・
//! transfer-*、Windows 実機)。

use sake_num::{Absent, OrAbsent};
use core::ops::Range;

use crate::format::Depth;
use crate::frame::cells::largest;
use crate::frame::{Frame, depth_value, indexed, read_plane};
use crate::image::{PixelFormat, Element, Image, Packing, Part, put_word};
use crate::names::Side;
use crate::number::{index_word, narrow, word};
use crate::pixel::{ScaleBias, Store};
use crate::transfer::Change;

/// 窓の `origin` から `size` 個続く画像の行か列。
#[derive(Clone, Copy, Debug)]
pub struct Stretch {
    /// 初めの列か行。負なら窓の外から始まる。
    pub origin: i32,
    /// 画像の画素の数。
    pub size: u32,
}

/// 画像の、窓にかかる一つの向きの続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Overlap {
    /// 窓の初めの列か行。
    pub window: u32,
    /// 画像の初めの列か行。
    pub image: u32,
    /// 数。
    pub count: u32,
}

impl Overlap {
    /// 窓のかかる所の `step` 番目の列か行。
    ///
    /// # 契約
    /// - 後: `window` に足した番目 (飽和) @test(sake-gl frame::read::tests::overlaps_cover_their_windows)
    #[must_use]
    pub const fn window_at(&self, step: u32) -> u32 {
        self.window.saturating_add(step)
    }

    /// 画像のかかる所の `step` 番目の列か行。
    ///
    /// # 契約
    /// - 後: `image` に足した番目 (飽和) @test(sake-gl frame::read::tests::overlaps_cover_their_windows)
    #[must_use]
    pub const fn image_at(&self, step: u32) -> u32 {
        self.image.saturating_add(step)
    }

    /// かかる所の窓の列か行。
    ///
    /// # 契約
    /// - 後: `window` から `count` 個 (飽和) @test(sake-gl frame::read::tests::overlaps_cover_their_windows)
    #[must_use]
    pub const fn windows(&self) -> core::ops::Range<u32> {
        self.window..self.window.saturating_add(self.count)
    }

    /// 窓の `origin` から `size` 個続く画像の、大きさ `limit` の窓にかかる所。
    ///
    /// # 契約
    /// - 後: 窓の外の列や行を除いた続き。かからなければ数は 0 @test(images_are_cut_at_the_window)
    ///
    /// 篩型で絞らない: ゲストの渡すどの位置と大きさでも
    #[must_use]
    pub fn new(Stretch { origin, size }: Stretch, limit: u32) -> Overlap {
        let window = origin.max(0).cast_unsigned();
        let image = if origin < 0 { origin.unsigned_abs() } else { 0 };
        Overlap { window, image, count: size.saturating_sub(image).min(limit.saturating_sub(window)) }
    }
}

/// 面を読むもの。
#[derive(Clone, Copy, Debug)]
pub struct Reader<'a> {
    /// 読む面。
    pub frame: &'a Frame,
    /// 読む色の面 (glReadBuffer)。
    pub side: Side,
    /// 値の変え方。
    pub change: Change<'a>,
}

impl Reader<'_> {
    /// 窓の行 `y` の列 `columns` の画素を、画像 `image` の並び `store` で `out` に書く。`bit` は一画素が一ビットの画像の、
    /// 初めのバイトの中の初めの画素の位置。
    ///
    /// # 契約
    /// - 後: 画素の成分だけが書かれる。一画素が一ビットの画像は、値の一番下のビットだけが変わる @test(rows_become_elements) @test(bits_keep_their_neighbours)
    /// - 変える: out
    ///
    /// 篩型で絞らない: 行と列は [`Overlap`] が窓の中にし、切れ端の長さは [`Image::piece`] が決める
    #[flux_rs::spec(fn(&Self, &Image, &Store, u32, Range<u32>, &mut [u8], u8))]
    pub fn row(&self, image: &Image, store: &Store, y: u32, columns: Range<u32>, out: &mut [u8], bit: u8) {
        let places = self.frame.row(y, columns.start, columns.end);
        match image.packing {
            Packing::Bits => {
                let part = image.format.parts().first().copied().absent(Absent::Empty, Part::Stencil);
                for (place, at) in places.zip(usize::from(bit)..) {
                    if let Some(byte) = out.get_mut(at / 8) {
                        let mask = store.bit(at);
                        *byte = if self.index(place, part) & 1 == 0 { *byte & !mask } else { *byte | mask };
                    }
                }
            }
            Packing::Elements(element) => {
                let parts = image.format.parts();
                let mut slots = out.chunks_exact_mut(element.bytes());
                for place in places {
                    let color = if parts.iter().any(|part| part.is_color()) { self.color(place) } else { [0.0; 4] };
                    // GDI Generic は BGRA で読むと、面のアルファを見ずに 1 を返す。
                    let color = if image.format == PixelFormat::Bgra { let [red, green, blue, _] = color; [red, green, blue, 1.0] } else { color };
                    for (part, slot) in parts.iter().zip(&mut slots) {
                        put_word(slot, self.element(place, color, *part, element), store.swap);
                    }
                }
            }
        }
    }

    /// 画素 `place` の色 `color` の、成分 `part` の要素。
    ///
    /// # 契約
    /// - 後: 色と明るさは [`Element::from_component`]、奥行きは [`Reader::depth`]、番号は [`Element::from_index`] @test(rows_become_elements)
    ///
    /// 篩型で絞らない: 番号は面の中のものだけを渡す
    fn element(&self, place: usize, [red, green, blue, alpha]: [f32; 4], part: Part, element: Element) -> [u8; 4] {
        match part {
            Part::Red => element.from_component(red),
            Part::Green => element.from_component(green),
            Part::Blue => element.from_component(blue),
            Part::Alpha => element.from_component(alpha),
            Part::Luminance => element.from_component((red + green + blue).min(1.0)),
            Part::Depth => self.depth(place, element),
            Part::Stencil | Part::Index => element.from_index(self.index(place, part)),
        }
    }

    /// 画素 `place` の、変えた色。
    ///
    /// # 契約
    /// - 後: 成分を最も大きい値の逆数倍した色 (無いアルファは 1) を変えたもの。番号の面では番号の色 @test(rows_become_elements)
    ///
    /// 篩型で絞らない: 番号は面の中のものだけを渡す
    fn color(&self, place: usize) -> [f32; 4] {
        if indexed(self.frame.format()) {
            return self.change.color_of_index(f64::from(self.number(place)));
        }
        let channels = self.frame.channels();
        let ([red, green, blue], [red_bits, green_bits, blue_bits]) = (channels.unpack(self.raw(place)), channels.bits());
        let unit = |value: u8, most: u8| f64::from(f32::from(value) * (1.0 / f32::from(most)));
        let alpha = self.frame.alpha_at(place).map(|alpha| unit(alpha, u8::MAX)).absent(Absent::NotFound, 1.0);
        let color = self.change.color([unit(red, largest(red_bits)), unit(green, largest(green_bits)), unit(blue, largest(blue_bits)), alpha]).map(narrow);
        if self.change.transfer.map_color { color.map(|value| (value * 255.0) * (1.0 / 255.0)) } else { color }
    }

    /// 読む色の面の、画素 `place` の値。
    ///
    /// # 契約
    /// - 後: DIB の画素の値 @test(rows_become_elements)
    ///
    /// 篩型で絞らない: 番号は面の中のものだけを渡す
    fn raw(&self, place: usize) -> u32 {
        self.frame.pixels(read_plane(self.side)).get(place).copied().absent(Absent::PastEnd, 0)
    }

    /// 読む色の面の、画素 `place` の番号。
    ///
    /// # 契約
    /// - 後: 画素の値の番号 @test(rows_become_elements)
    ///
    /// 篩型で絞らない: 番号は面の中のものだけを渡す
    fn number(&self, place: usize) -> u32 {
        self.frame.index_at(read_plane(self.side), place)
    }

    /// 画素 `place` の色の番号かステンシルの値の、変えた語。
    ///
    /// # 契約
    /// - 後: `part` がステンシルならステンシルの値、他は色の番号 @test(rows_become_elements) @test(bits_keep_their_neighbours)
    ///
    /// 篩型で絞らない: 番号は面の中のものだけを渡す
    fn index(&self, place: usize, part: Part) -> u32 {
        index_word(if part == Part::Stencil { self.change.stencil(f64::from(self.frame.stencil_at(place))) } else { self.change.index(f64::from(self.number(place))) })
    }

    /// 画素 `place` の奥行きの要素。
    ///
    /// # 契約
    /// - 後: 変えない奥行きの、符号の無い 32 ビットは固定小数点の 32 ビット、符号の無い 16 ビットは上の 16 ビット。他は 0 から 1 の値を変えたもの @test(depths_are_read_as_measured)
    ///
    /// 篩型で絞らない: 番号は面の中のものだけを渡す
    fn depth(&self, place: usize, element: Element) -> [u8; 4] {
        let (held, bits) = (self.frame.depth_at(place), self.frame.format().depth);
        let by = self.change.transfer.depth;
        // 下の 32 ビットを、窓の奥行きの 32 ビットの面の置き方にしたもの。
        let low = word(held & u64::from(u32::MAX)) << if matches!(bits, Depth::Bits16) { 16 } else { 0 };
        match element {
            Element::UnsignedInt if by == ScaleBias::NONE => low.to_le_bytes(),
            Element::UnsignedShort if by == ScaleBias::NONE => (low >> 16).to_le_bytes(),
            Element::Byte | Element::UnsignedByte | Element::Short | Element::UnsignedShort | Element::Int | Element::UnsignedInt | Element::Float => {
                element.from_component((depth_value(held, bits) * by.scale + by.bias).clamp(0.0, 1.0))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::frame::read::Stretch;
    use sake_geom::Size;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn overlaps_cover_their_windows(window in any::<u32>(), image in any::<u32>(), count in any::<u32>()) {
            let overlap = super::Overlap { window, image, count };
            prop_assert_eq!([overlap.window_at(count), overlap.image_at(count)], [window.saturating_add(count), image.saturating_add(count)]);
            let windows = overlap.windows();
            prop_assert_eq!([windows.start, windows.end], [window, window.saturating_add(count)]);
        }
    }

    use super::{Overlap, Reader};
    use crate::format::Number;
    use crate::frame::Frame;
    use crate::image::{Element, Image, Packing, PixelFormat};
    use crate::maps::Maps;
    use crate::names::Side;
    use crate::pixel::{ScaleBias, Store, Transfer};
    use crate::transfer::Change;

    fn read(frame: &Frame, transfer: &Transfer, format: PixelFormat, packing: Packing, count: u32, out: &mut [u8]) {
        let maps = Maps::default();
        let reader = Reader { frame, side: Side::Front, change: Change { transfer, maps: &maps } };
        reader.row(&Image { width: count, height: 1, format, packing }, &Store::START, 0, 0..count, out, 3);
    }

    fn frame(number: u32) -> Frame {
        Frame::new(Number::new(number).unwrap().format(), Size { width: 2, height: 1 })
    }

    #[test]
    fn images_are_cut_at_the_window() {
        assert_eq!(Overlap::new(Stretch { origin: -3, size: 10 }, 4), Overlap { window: 0, image: 3, count: 4 });
        assert_eq!(Overlap::new(Stretch { origin: 2, size: 10 }, 4), Overlap { window: 2, image: 0, count: 2 });
        assert_eq!([Overlap::new(Stretch { origin: 9, size: 10 }, 4).count, Overlap::new(Stretch { origin: -10, size: 10 }, 4).count], [0, 0]);
    }

    #[test]
    fn rows_become_elements() {
        let mut frame = frame(1);
        frame.front = vec![0x00ff_8000, 0x0000_0033];
        frame.stencil = vec![7, 8];
        let byte = Packing::Elements(Element::UnsignedByte);
        let mut out = [9; 9];
        read(&frame, &Transfer::START, PixelFormat::Rgba, byte, 2, &mut out);
        assert_eq!(out, [255, 128, 0, 255, 0, 0, 51, 255, 9]);
        read(&frame, &Transfer::START, PixelFormat::Luminance, byte, 2, &mut out);
        assert_eq!(out[..2], [255, 51]);
        read(&frame, &Transfer { index_offset: 1, ..Transfer::START }, PixelFormat::StencilIndex, Packing::Elements(Element::Short), 2, &mut out);
        assert_eq!(out[..5], [8, 0, 9, 0, 0]);
        read(&frame, &Transfer { map_color: true, ..Transfer::START }, PixelFormat::Red, byte, 1, &mut out);
        assert_eq!(out[0], 0);
    }

    #[test]
    fn bits_keep_their_neighbours() {
        let mut frame = frame(29);
        frame.front = vec![4, 5];
        let mut out = [0xff, 0xff];
        read(&frame, &Transfer::START, PixelFormat::ColorIndex, Packing::Bits, 2, &mut out);
        assert_eq!(out, [0xef, 0xff]);
    }

    #[test]
    fn depths_are_read_as_measured() {
        let mut deep = frame(1);
        deep.depth = vec![1 << 32, 0x8000_1234];
        let depth = |frame: &Frame, by: ScaleBias, element: Element| {
            let mut out = [0; 8];
            read(frame, &Transfer { depth: by, ..Transfer::START }, PixelFormat::DepthComponent, Packing::Elements(element), 2, &mut out);
            out
        };
        assert_eq!(depth(&deep, ScaleBias::NONE, Element::UnsignedInt), [0, 0, 0, 0, 0x34, 0x12, 0, 0x80]);
        assert_eq!(depth(&deep, ScaleBias::NONE, Element::UnsignedByte)[..2], [255, 128]);
        assert_eq!(depth(&deep, ScaleBias { scale: 0.0, bias: 1.0 }, Element::UnsignedShort)[..4], [0xff; 4]);
        let mut shallow = frame(2);
        if shallow.format().depth.bits() == 16 {
            shallow.depth = vec![0xfffe, 0x1234];
            assert_eq!(depth(&shallow, ScaleBias::NONE, Element::UnsignedInt), [0, 0, 0xfe, 0xff, 0, 0, 0x34, 0x12]);
            assert_eq!(depth(&shallow, ScaleBias::NONE, Element::UnsignedShort)[..4], [0xfe, 0xff, 0x34, 0x12]);
        }
    }
}
