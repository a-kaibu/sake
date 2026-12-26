use crate::texture::upload::Elements;
use sake_geom::Size;
use sake_geom::Span;
use proptest::prelude::*;

use super::{Direction, Element, Image, Packing, Part, PixelFormat, TypeName, put_word, words};
use crate::number::narrow;
use crate::error::GlError;
use crate::format::Kind;
use crate::pixel::{Alignment, ScaleBias, Store};

#[test]
fn formats_list_their_parts() {
    assert_eq!(PixelFormat::Bgra.parts(), [Part::Blue, Part::Green, Part::Red, Part::Alpha]);
    assert_eq!(PixelFormat::ALL.iter().filter(|format| format.parts().iter().all(|part| part.is_color())).count(), 10);
    assert!(PixelFormat::ALL.iter().all(|format| (1..=4).contains(&format.parts().len())));
}

#[test]
fn elements_come_back_as_measured() {
    // 0.5 を読んだ値 (read-*): 符号の無い 8 ビットだけが四捨五入。
    let read = [Element::Byte, Element::UnsignedByte, Element::Short, Element::UnsignedShort, Element::Int, Element::UnsignedInt].map(|kind| i32::from_le_bytes(kind.from_component(0.5)));
    assert_eq!(read, [63, 128, 16383, 32767, 1_073_741_248, 2_147_482_496]);
    assert_eq!(Element::UnsignedInt.from_component(1.0), 4_294_964_992u32.to_le_bytes());
    assert_eq!(Element::Float.from_component(0.25), 0.25f32.to_le_bytes());
    assert_eq!([Element::Byte, Element::Short, Element::Int].map(|kind| u32::from_le_bytes(kind.from_index(u32::MAX))), [0x7f, 0x7fff, 0x7fff_ffff]);
    assert_eq!(Element::Float.from_index(3), 3f32.to_le_bytes());
    assert_eq!([Element::Byte, Element::Short, Element::Float].map(Element::bytes), [1, 2, 4]);
}

#[test]
fn elements_become_the_measured_values() {
    assert_eq!(Element::Byte.component([0x80, 0, 0, 0]), -1.0);
    assert_eq!(Element::UnsignedShort.component([0xff, 0xff, 0, 0]), 1.0);
    assert_eq!([f32::NAN, f32::NEG_INFINITY, 2.0].map(|value| Element::Float.component(value.to_le_bytes())), [0.0, -1.0, 2.0]);
    let wide = |kind: Element, word: u32| narrow(kind.component(word.to_le_bytes())).to_bits();
    assert_eq!([wide(Element::UnsignedInt, 0x8c6f_5235), wide(Element::Int, 0x00e3_c6a9)], [0x3f0c_6f56, 0x3be3_c6b1]);
    assert_eq!(Element::Int.number((-5i32).to_le_bytes()), -5.0);
}

#[test]
fn depth_elements_become_fixed_points() {
    assert_eq!(Element::UnsignedInt.depth([0xff; 4], ScaleBias::NONE), 0xffff_fffe);
    assert_eq!(Element::Float.depth(1f32.to_le_bytes(), ScaleBias::NONE), 1 << 32);
    assert_eq!(Element::Float.depth(1f32.to_le_bytes(), ScaleBias { scale: 0.5, bias: 0.25 }), 3 << 30);
}

#[test]
fn images_are_checked_in_the_measured_order() {
    let read = |[width, height]: [i32; 2], format, kind| Image::new(Size { width, height }, Elements { format, kind }, Direction::Read, Kind::Rgb).err();
    assert_eq!(read([-1, 1], 0x1900, 0), Some(GlError::InvalidEnum));
    assert_eq!(read([-1, 1], 0x1900, 0x1401), Some(GlError::InvalidValue));
    assert_eq!(read([1, 1], 0x1900, 0x1a00), Some(GlError::InvalidOperation));
    assert_eq!(read([1, 1], 0x1908, 0x1a00), Some(GlError::InvalidOperation));
    assert_eq!(read([1, 1], 0x1901, 0x1a00), None);
    assert_eq!(Image::new(Size { width: 1, height: 1 }, Elements { format: 0x1908, kind: 0x1a00 }, Direction::Draw, Kind::Rgb), Err(GlError::InvalidEnum));
    let numbered = |format, kind| Image::new(Size { width: 1, height: 1 }, Elements { format, kind }, Direction::Draw, Kind::Index).err();
    assert_eq!(numbered(0x1908, 0x1401), Some(GlError::InvalidOperation));
    assert_eq!(numbered(0x1908, 0x1a00), Some(GlError::InvalidOperation));
    assert_eq!([numbered(0x1900, 0x1401), numbered(0x1901, 0x1401), numbered(0x1902, 0x1406)], [None; 3]);
    assert_eq!(Image::new(Size { width: 1, height: 1 }, Elements { format: 0x1900, kind: 0x1401 }, Direction::Draw, Kind::Rgb).map(|image| image.packing), Ok(Packing::Elements(Element::UnsignedByte)));
    assert_eq!(TypeName::ALL.iter().filter(|name| Packing::from(**name) == Packing::Bits).count(), 1);
}

#[test]
fn rows_follow_the_store() {
    let image = Image { width: 3, height: 2, format: PixelFormat::Rgb, packing: Packing::Elements(Element::UnsignedByte) };
    let store = Store { skip_rows: 1, skip_pixels: 2, ..Store::START };
    let piece = image.piece(&store, 1, Span { start: 1, len: 2 });
    assert_eq!((piece.at, piece.len, piece.bit), (2 * 12 + 3 * 3, 6, 0));
    // 要素が境より大きければ、行は境に揃わない。
    let wide = Image { packing: Packing::Elements(Element::Short), ..image };
    assert_eq!([wide.unit(false), wide.unit(true)], [2, 6]);
    assert_eq!(wide.piece(&Store { alignment: Alignment::One, ..Store::START }, 1, Span { start: 0, len: 1 }).at, 18);
    let bits = Image { width: 10, packing: Packing::Bits, format: PixelFormat::StencilIndex, height: 2 };
    let piece = bits.piece(&store, 0, Span { start: 7, len: 3 });
    assert_eq!(bits.unit(true), 1);
    assert_eq!((piece.at, piece.len, piece.bit), (4 + 1, 1, 1));
}

#[test]
fn words_are_swapped() {
    let bytes = [1, 2, 3, 4, 5];
    assert_eq!(words(&bytes, Element::Short, false), [[1, 2, 0, 0], [3, 4, 0, 0]]);
    assert_eq!(words(&bytes, Element::Int, true), [[4, 3, 2, 1]]);
    let mut out = [0; 2];
    put_word(&mut out, [1, 2, 3, 4], true);
    assert_eq!(out, [2, 1]);
}

/// 要素を一つずつ置いて行の境まで詰め物を足す、遅い数え方の行の間隔。
fn stride(row: u64, size: u64, alignment: u64) -> u64 {
    let mut at = row;
    // 要素が境以上に大きければ揃えない。
    while size < alignment && !at.is_multiple_of(alignment) {
        at = at.saturating_add(1);
    }
    at
}

fn stores() -> impl Strategy<Value = Store> {
    let alignment = prop_oneof![Just(Alignment::One), Just(Alignment::Two), Just(Alignment::Four), Just(Alignment::Eight)];
    (alignment, 0..40u32, 0..5u32, 0..20u32).prop_map(|(alignment, row_length, skip_rows, skip_pixels)| Store { row_length, skip_rows, skip_pixels, alignment, ..Store::START })
}

fn elements() -> impl Strategy<Value = Element> {
    prop_oneof![
        Just(Element::Byte),
        Just(Element::UnsignedByte),
        Just(Element::Short),
        Just(Element::UnsignedShort),
        Just(Element::Int),
        Just(Element::UnsignedInt),
        Just(Element::Float),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn pieces_are_found_where_counting_finds_them(width in 0..40u32, format in proptest::sample::select(PixelFormat::ALL), element in elements(), store in stores(), row in 0..6u32, first in 0..20u32, count in 0..20u32) {
        let image = Image { width, height: 8, format, packing: Packing::Elements(element) };
        let size = u64::try_from(element.bytes()).unwrap();
        let group = size.saturating_mul(u64::try_from(format.parts().len()).unwrap());
        let length = u64::from(if store.row_length == 0 { width } else { store.row_length });
        let line = stride(group.saturating_mul(length), size, u64::from(store.alignment.bytes()));
        let above: u64 = (0..store.skip_rows.saturating_add(row)).map(|_| line).sum();
        let left: u64 = (0..store.skip_pixels.saturating_add(first)).map(|_| group).sum();
        let piece = image.piece(&store, row, Span { start: first, len: count });
        prop_assert_eq!((piece.at, piece.len, piece.bit), (above.saturating_add(left), u64::from(count).saturating_mul(group), 0));
    }

    #[test]
    fn bit_pieces_are_found_where_counting_finds_them(width in 0..80u32, store in stores(), row in 0..6u32, first in 0..20u32, count in 0..20u32) {
        let image = Image { width, height: 8, format: PixelFormat::StencilIndex, packing: Packing::Bits };
        let length = if store.row_length == 0 { width } else { store.row_length };
        let bytes: u64 = (0..length).filter(|bit| bit % 8 == 0).map(|_| 1).sum();
        let line = stride(bytes, 1, u64::from(store.alignment.bytes()).max(1));
        // 一ビットの画像は、境が 1 でも境の倍数に揃える。
        let line = line.next_multiple_of(u64::from(store.alignment.bytes()));
        let start = u64::from(store.skip_pixels.saturating_add(first));
        let used: std::collections::BTreeSet<u64> = (start..start.saturating_add(u64::from(count))).map(|bit| bit / 8).collect();
        let piece = image.piece(&store, row, Span { start: first, len: count });
        prop_assert_eq!(piece.at, u64::from(store.skip_rows.saturating_add(row)).saturating_mul(line).saturating_add(start / 8));
        prop_assert_eq!(u64::from(piece.bit), start % 8);
        if count > 0 {
            prop_assert_eq!(piece.len, u64::try_from(used.len()).unwrap());
        }
    }

    #[test]
    fn swapped_words_come_back(element in elements(), swap in any::<bool>(), bytes in proptest::collection::vec(any::<u8>(), 0..32)) {
        let made = words(&bytes, element, swap);
        prop_assert_eq!(made.len(), bytes.len().checked_div(element.bytes()).unwrap());
        let mut back = vec![0; made.len().saturating_mul(element.bytes())];
        for (to, word) in back.chunks_mut(element.bytes()).zip(made) {
            put_word(to, word, swap);
        }
        prop_assert_eq!(&back[..], &bytes[..back.len()]);
    }

    /// 番号は、型の下のビットだけが残る。
    #[test]
    fn indices_keep_their_low_bits(element in elements(), index in any::<u32>()) {
        let mask = match element {
            Element::Byte => 0x7f,
            Element::Short => 0x7fff,
            Element::Int => 0x7fff_ffff,
            Element::UnsignedByte => 0xff,
            Element::UnsignedShort => 0xffff,
            Element::UnsignedInt => u32::MAX,
            Element::Float => return Ok(()),
        };
        prop_assert_eq!(element.number(element.from_index(index)), f64::from(index & mask));
    }

    /// 成分を要素にして成分に戻すと、型の刻みの内の値。
    #[test]
    fn components_come_back_within_a_step(element in elements(), value in prop_oneof![0.0..=1.0f32, Just(0.0), Just(1.0)]) {
        let step = match element {
            Element::Byte => 1.0 / 127.0,
            Element::UnsignedByte => 1.0 / 255.0,
            Element::Short => 1.0 / 32767.0,
            Element::UnsignedShort => 1.0 / 65535.0,
            // 32 ビットの整数は単精度を経るので、単精度の刻み。
            Element::Int | Element::UnsignedInt => 1.0e-6,
            Element::Float => 0.0,
        };
        let back = element.component(element.from_component(value));
        prop_assert!((back - f64::from(value)).abs() <= step, "{element:?} {value} {back}");
    }
}

proptest! {
    #[test]
    fn a_row_unit_is_one_part_or_a_whole_pixel(word in 0x1900..0x190bu32, kind in 0x1400..0x1407u32, whole: bool) {
        let (Some(format), Some(name)) = (PixelFormat::new(word), TypeName::new(kind)) else { return Ok(()) };
        let image = Image { width: 1, height: 1, format, packing: Packing::from(name) };
        let expected = match image.packing {
            Packing::Bits => 1,
            Packing::Elements(element) => {
                let parts = if whole { u32::try_from(format.parts().len()).unwrap_or(0) } else { 1 };
                let one = match element {
                    Element::UnsignedByte | Element::Byte => 1,
                    Element::UnsignedShort | Element::Short => 2,
                    Element::UnsignedInt | Element::Int | Element::Float => 4,
                };
                parts.saturating_mul(one)
            }
        };
        prop_assert_eq!(image.unit(whole), expected);
    }
}

/// 乱数の入力で性質を確かめる。
mod random {
    use proptest::prelude::*;

    use crate::image::Element;

    proptest! {
        /// テクスチャの値は、符号なし 16 ビットだけ 65535 倍を丸める。
        #[test]
        fn texels_round_to_the_nearest_short(value in 0.0f32..=1.0, element in super::elements()) {
            let word = element.from_texel(value);
            if element == Element::UnsignedShort {
                let [low, high, ..] = word;
                prop_assert!((f32::from(u16::from_le_bytes([low, high])) - value * 65535.0).abs() <= 0.502);
            } else {
                prop_assert_eq!(word, element.from_component(value));
            }
        }
    }
}
