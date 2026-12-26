use sake_geom::Span;
use proptest::prelude::*;

use super::{Extent, Refusal, Sheet, Words, image_of, indexed, narrowed, row_piece, widen};
use crate::image::{Element, Image, Packing, PixelFormat, TypeName};
use crate::pixel::{Alignment, Store};

fn sheet(width: u32, height: u32, values: &[u16]) -> Sheet {
    Sheet { size: Extent { width, height }, parts: 1, values: values.to_vec() }
}

fn scaled(from: &Sheet, width: u32, height: u32) -> Vec<u16> {
    from.scaled(Extent { width, height }).map_or_else(Vec::new, |to| to.values)
}

#[test]
fn refusals_have_the_measured_values() {
    let size = Extent { width: 1, height: 1 };
    assert_eq!(image_of(Words { format: 0x8000, kind: 0x1401 }, size), Err(Refusal::Enum));
    assert_eq!(image_of(Words { format: 0x1907, kind: 0x140a }, size), Err(Refusal::Enum));
    assert_eq!([Refusal::Enum, Refusal::Value, Refusal::Memory, Refusal::Unready].map(Refusal::code), [0x18a24, 0x18a25, 0x18a26, 0x505]);
}

#[test]
fn huge_images_are_refused() {
    assert_eq!(Extent { width: 1 << 14, height: 1 << 14 }.values(1), Some(1 << 28));
    assert_eq!(Extent { width: 1 << 14, height: 1 << 14 }.values(2), None);
    assert_eq!(sheet(1, 1, &[0]).scaled(Extent { width: u32::MAX, height: u32::MAX }), None);
    assert_eq!(sheet(0, 1, &[]).scaled(Extent { width: 1, height: 1 }), None);
}

#[test]
fn sizes_round_to_the_nearest_power() {
    let rounded = |side| Extent { width: side, height: 1 }.rounded(1024).width;
    assert_eq!([1, 3, 5, 6, 7, 1500, 4000].map(rounded), [1, 4, 4, 8, 8, 1024, 1024]);
}

#[test]
fn levels_halve_down_to_one() {
    let next = |from: &Sheet| from.next();
    let second = next(&sheet(4, 1, &[10, 20, 30, 41])).unwrap();
    assert_eq!((second.size, second.values.clone()), (Extent { width: 2, height: 1 }, vec![15, 35]));
    assert_eq!(next(&second).and_then(|third| next(&third)), None);
    assert_eq!(next(&sheet(2, 2, &[1, 2, 3, 4])).map(|one| one.values), Some(vec![3]));
}

#[test]
fn halving_rounds_and_boxes_truncate() {
    assert_eq!(scaled(&sheet(2, 2, &[1, 2, 3, 4]), 1, 1), [3]);
    assert_eq!(scaled(&sheet(3, 1, &[0, 10, 21]), 2, 1), [3, 17]);
}

#[test]
fn enlarging_wraps_around_the_edges() {
    assert_eq!(scaled(&sheet(2, 1, &[100, 200]), 4, 1), [125, 125, 175, 175]);
}

#[test]
fn elements_become_sixteen_bits() {
    let cases = [(Element::UnsignedByte, 255.0, 65535), (Element::Byte, -1.0, 65020), (Element::Short, -2.0, 65532), (Element::Int, -32768.0, 65535), (Element::Float, 1.0, 65535), (Element::Float, f64::NAN, 0)];
    for (element, number, value) in cases {
        assert_eq!(widen(element, number, false), value, "{element:?} {number}");
    }
    assert_eq!((widen(Element::Byte, -1.0, true), narrowed(Element::Float, 2, true)), (65535, 2.0_f32.to_le_bytes()));
    assert_eq!(narrowed(Element::UnsignedInt, 0x1234, false), 0x1234_1234_u32.to_le_bytes());
    assert!(indexed(PixelFormat::StencilIndex) && !indexed(PixelFormat::DepthComponent));
}

#[test]
fn rows_come_back_through_the_store() {
    let image = Image { width: 9, height: 2, format: PixelFormat::ColorIndex, packing: Packing::Bits };
    let store = Store { lsb_first: true, alignment: Alignment::One, ..Store::START };
    let rows = vec![vec![0xa5, 0x01], vec![0x0f, 0x00]];
    let read = Sheet::read(&image, &store, &rows);
    assert_eq!(read.written(&image, &store, 0, &[0, 0]), [0xa5, 0x01]);
    assert_eq!(read.written(&image, &store, 1, &[0, 0xfe]), [0x0f, 0xfe]);
}

#[test]
fn bitmaps_hold_a_bit_for_each_part() {
    let image = Image { width: 4, height: 2, format: PixelFormat::Rgb, packing: Packing::Bits };
    let piece = row_piece(&image, &Sheet::PACKED, 1);
    assert_eq!((piece.at, piece.len), (2, 2));
}

proptest! {
    #[test]
    fn a_flat_image_stays_flat(value: u16, from in (1_u32..9, 1_u32..9), to in (1_u32..9, 1_u32..9)) {
        let count = |(width, height): (u32, u32)| usize::try_from(width.saturating_mul(height));
        let flat = sheet(from.0, from.1, &vec![value; count(from)?]);
        let result = scaled(&flat, to.0, to.1);
        prop_assert_eq!(result.len(), count(to)?);
        prop_assert!(result.iter().all(|&got| value.abs_diff(got) <= 1));
    }

    #[test]
    fn unsigned_shorts_round_trip(values in proptest::collection::vec(any::<u16>(), 6), swap: bool) {
        let image = Image { width: 3, height: 2, format: PixelFormat::Red, packing: Packing::Elements(Element::UnsignedShort) };
        let store = Store { swap, ..Sheet::PACKED };
        let given = sheet(3, 2, &values);
        let rows: Vec<Vec<u8>> = (0..2).map(|line| given.written(&image, &store, line, &[0; 6])).collect();
        prop_assert_eq!(Sheet::read(&image, &store, &rows).values, values);
    }
}

fn format_and_packing() -> impl Strategy<Value = (PixelFormat, Packing)> {
    (0x1900..0x190bu32, prop_oneof![Just(Packing::Bits), Just(Packing::Elements(Element::UnsignedByte)), Just(Packing::Elements(Element::Float))])
        .prop_map(|(word, packing)| (PixelFormat::new(word).unwrap_or(PixelFormat::ColorIndex), packing))
}

proptest! {
    #[test]
    fn a_row_of_bits_is_a_row_of_as_many_bits_as_parts((format, packing) in format_and_packing(), width in 0..40u32, row_length in 0..50u32, skip in 0..20u32, line in 0..5u32) {
        let image = Image { width, height: 5, format, packing };
        let store = Store { row_length, skip_pixels: skip, ..Sheet::PACKED };
        let piece = row_piece(&image, &store, line);
        let parts = if packing == Packing::Bits { u32::try_from(format.parts().len()).unwrap_or(0) } else { 1 };
        let long = Image { width: width.saturating_mul(parts), ..image };
        let wide = Store { row_length: row_length.saturating_mul(parts), skip_pixels: skip.saturating_mul(parts), ..store };
        prop_assert_eq!(piece, long.piece(&wide, line, Span { start: 0, len: long.width }));
    }

    #[test]
    fn words_name_an_image_when_both_are_known(format in prop_oneof![0x1900..0x190cu32, any::<u32>()], kind in prop_oneof![0x13ff..0x140cu32, 0x19ffu32..0x1a02, any::<u32>()], width: u32, height: u32) {
        let made = image_of(Words { format, kind }, Extent { width, height });
        let expected = PixelFormat::new(format).zip(TypeName::new(kind)).map(|(format, name)| Image { width, height, format, packing: Packing::from(name) });
        prop_assert_eq!(made, expected.ok_or(Refusal::Enum));
    }

    #[test]
    fn color_and_stencil_numbers_are_the_only_unscaled_formats(word in 0x1900..0x190bu32) {
        if let Some(format) = PixelFormat::new(word) {
            prop_assert_eq!(indexed(format), word == 0x1900 || word == 0x1901);
        }
    }

    #[test]
    fn packed_rows_read_back_as_the_same_sheet(width in 1..6u32, height in 1..5u32, values in proptest::collection::vec(any::<u16>(), 20)) {
        let image = Image { width, height, format: PixelFormat::Red, packing: Packing::Elements(Element::UnsignedShort) };
        let count = usize::try_from(width.saturating_mul(height)).unwrap_or(0);
        let given = Sheet { size: Extent { width, height }, parts: 1, values: values.into_iter().take(count).collect() };
        let rows = given.packed(&image);
        prop_assert!(rows.iter().all(|row| row.len() == usize::try_from(width.saturating_mul(2)).unwrap_or(0)));
        prop_assert_eq!(Sheet::read(&image, &Sheet::PACKED, &rows), given);
    }
}
