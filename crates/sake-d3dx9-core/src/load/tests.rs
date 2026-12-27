//! 画素の直し方の性質。

use proptest::prelude::*;

use sake_geom::Size;

use super::{At, Axis, Cells, Colors, Filter, Format, Image, Kind, Precision, Solid, bias, halved, kernel, load, load_colors, load_solid};
use crate::samples::config;

fn formats() -> impl Strategy<Value = Format> {
    proptest::sample::select(&Format::ALL[..])
}

fn kinds() -> impl Strategy<Value = Kind> {
    prop_oneof![Just(Kind::None), Just(Kind::Point), Just(Kind::Linear), Just(Kind::Triangle), Just(Kind::Box)]
}

fn pixel() -> impl Strategy<Value = [u8; 4]> {
    any::<[u8; 4]>()
}

fn filter() -> impl Strategy<Value = Filter> {
    (kinds(), any::<bool>(), any::<bool>(), any::<bool>(), any::<bool>()).prop_map(|(kind, mirror_u, mirror_v, mirror_w, dither)| Filter { kind, mirror_u, mirror_v, mirror_w, dither })
}

#[test]
fn codes_round_trip() {
    for format in Format::ALL {
        assert_eq!(Format::from_code(format.code()), Some(format));
    }
    assert_eq!(Format::from_code(0), None);
}

#[test]
fn the_default_filter_is_a_dithered_triangle() {
    assert_eq!(Filter::read(u32::MAX), Ok(Filter { kind: Kind::Triangle, mirror_u: false, mirror_v: false, mirror_w: false, dither: true }));
}

#[test]
fn only_exact_halves_use_the_box() {
    assert!(halved(Size { width: 8, height: 1 }, Size { width: 4, height: 1 }));
    assert!(!halved(Size { width: 8, height: 3 }, Size { width: 4, height: 1 }));
    assert!(!halved(Size { width: 4, height: 4 }, Size { width: 3, height: 2 }));
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn rows_hold_every_pixel(format in formats(), width in 0u32..4096) {
        prop_assert_eq!(format.row_bytes(width), width.saturating_mul(format.bytes()));
    }

    #[test]
    fn decoded_colors_are_in_range(format in formats(), bytes in pixel()) {
        for value in format.decode(&bytes) {
            prop_assert!((0.0..=1.0).contains(&value));
        }
    }

    #[test]
    fn encoded_pixels_have_the_formats_size(format in formats(), color in any::<[f32; 4]>(), dither in any::<bool>(), x in any::<u32>(), y in any::<u32>()) {
        let bytes = format.encode(color, bias(dither, At { x, y, z: 0 }, 8), Precision::Double);
        let used = usize::try_from(format.bytes()).unwrap_or(8);
        prop_assert!(bytes.iter().skip(used).all(|&byte| byte == 0));
    }

    /// 直して読み戻すと同じバイトになる (無い成分の桁は 0 から始める)。
    #[test]
    fn decoding_an_encoded_pixel_keeps_it(format in formats(), bytes in pixel()) {
        let first = format.encode(format.decode(&bytes), 0.5, Precision::Double);
        let used = usize::try_from(format.bytes()).unwrap_or(8);
        let again = format.encode(format.decode(first.get(..used).unwrap_or(&[])), 0.5, Precision::Double);
        prop_assert_eq!(first, again);
    }

    /// 元の値がちょうど表せる段なら、ディザをしても変わらない。
    #[test]
    fn dithering_keeps_exact_values(bytes in pixel(), x in any::<u32>(), y in any::<u32>()) {
        let color = Format::A8R8G8B8.decode(&bytes);
        let made = Format::A8R8G8B8.encode(color, bias(true, At { x, y, z: 0 }, 8), Precision::Double);
        prop_assert_eq!(made.first_chunk::<4>(), Some(&bytes));
    }

    #[test]
    fn kernels_stay_inside_the_source(kind in kinds(), from in 1u32..40, to in 0u32..40, mirror in any::<bool>(), halved in any::<bool>()) {
        let taps = kernel(kind, Axis { from, to, mirror, halved });
        prop_assert_eq!(taps.len(), usize::try_from(to).unwrap_or(0));
        prop_assert!(taps.iter().flatten().all(|&(at, _)| at < from));
    }

    #[test]
    fn kernel_weights_add_up_to_one(kind in kinds(), from in 1u32..40, to in 1u32..40, mirror in any::<bool>()) {
        let halved = halved(Size { width: from, height: 1 }, Size { width: to, height: 1 });
        for (at, taps) in (0u32..).zip(kernel(kind, Axis { from, to, mirror, halved })) {
            if kind == Kind::None && at >= from {
                prop_assert!(taps.is_empty());
            } else {
                let sum: f32 = taps.iter().map(|&(_, weight)| weight).sum();
                prop_assert!((sum - 1.0).abs() < 1e-5, "{sum}");
            }
        }
    }

    #[test]
    fn loads_have_the_targets_size(from in formats(), to in formats(), filter in filter(), size in (1u32..6, 1u32..6, 0u32..6, 0u32..6), key in any::<u32>()) {
        let (width, height, wide, high) = size;
        let pitch = width.saturating_mul(from.bytes());
        let bytes = vec![0x5Au8; usize::try_from(pitch.saturating_mul(height)).unwrap_or(0)];
        let made = load(Image { format: from, width, height, pitch, bytes: &bytes }, to, Size { width: wide, height: high }, filter, key);
        prop_assert_eq!(made.map(|made| made.len()), usize::try_from(wide.saturating_mul(high).saturating_mul(to.bytes())).ok());
    }

    #[test]
    fn the_same_shape_is_copied(format in formats(), filter in filter(), data in proptest::collection::vec(any::<u8>(), 64)) {
        let pitch = 4u32.saturating_mul(format.bytes());
        let used = usize::try_from(pitch.saturating_mul(4)).unwrap_or(0);
        let made = load(Image { format, width: 4, height: 4, pitch, bytes: &data }, format, Size { width: 4, height: 4 }, filter, 0);
        prop_assert_eq!(made.as_deref(), data.get(..used));
    }

    #[test]
    fn solids_have_the_targets_size(format in formats(), to in formats(), filter in filter(), size in (1u32..5, 1u32..5, 1u32..4), made in (0u32..5, 0u32..5, 0u32..4)) {
        let (width, height, depth) = size;
        let pitch = width.saturating_mul(format.bytes());
        let slice_pitch = pitch.saturating_mul(height);
        let bytes = vec![0x5Au8; usize::try_from(slice_pitch.saturating_mul(depth)).unwrap_or(0)];
        let source = Solid { slice: Image { format, width, height, pitch, bytes: &bytes }, depth, slice_pitch };
        let cells = Cells { size: Size { width: made.0, height: made.1 }, depth: made.2 };
        let pixels = made.0.saturating_mul(made.1).saturating_mul(made.2).saturating_mul(to.bytes());
        prop_assert_eq!(load_solid(source, to, cells, filter, 0).map(|made| made.len()), usize::try_from(pixels).ok());
    }

    #[test]
    fn the_same_solid_is_copied(format in formats(), filter in filter(), data in proptest::collection::vec(any::<u8>(), 64)) {
        let pitch = 2u32.saturating_mul(format.bytes());
        let slice_pitch = pitch.saturating_mul(2);
        let used = usize::try_from(slice_pitch.saturating_mul(2)).unwrap_or(0);
        let source = Solid { slice: Image { format, width: 2, height: 2, pitch, bytes: &data }, depth: 2, slice_pitch };
        let made = load_solid(source, format, Cells { size: Size { width: 2, height: 2 }, depth: 2 }, filter, 0);
        prop_assert_eq!(made.as_deref(), data.get(..used));
    }
}

proptest::proptest! {
    #[test]
    fn dithered_and_point_solids_are_pinned(filter in filter(), from in (1u32..5, 1u32..5, 1u32..5), to in (1u32..5, 1u32..5, 1u32..5)) {
        let cells = |(width, height, depth): (u32, u32, u32)| Cells { size: Size { width, height }, depth };
        let (from, to) = (cells(from), cells(to));
        if filter.dither || matches!(filter.kind, Kind::None | Kind::Point) || from == to {
            prop_assert!(!filter.unpinned(from, to));
        }
    }

    #[test]
    fn a_shrunk_cube_face_is_unpinned(filter in filter(), width in 1u32..16, height in 1u32..16, to in 1u32..16) {
        let (from, shrunk) = (Size { width, height }, Size { width: to, height: to });
        if filter.dither || matches!(filter.kind, Kind::None | Kind::Point | Kind::Linear) || (to >= width && to >= height) {
            prop_assert!(!filter.unpinned_on_face(from, shrunk));
        }
    }

    #[test]
    fn a_cube_face_mirrors_its_edges(filter in filter()) {
        let faced = filter.on_cube_face();
        prop_assert_eq!(faced, Filter { mirror_u: true, mirror_v: true, ..filter });
    }
}

/// 立体の面は、偶数の行は面の番号だけ右の、奇数の行は左の列の値を使う。
#[test]
fn slices_shift_the_dither_by_their_number() {
    for z in 0..4 {
        for x in 0..8 {
            assert_eq!(bias(true, At { x, y: 0, z }, 8).to_bits(), bias(true, At { x: x + z, y: 0, z: 0 }, 8).to_bits());
            assert_eq!(bias(true, At { x: x + z, y: 1, z }, 8).to_bits(), bias(true, At { x, y: 1, z: 0 }, 8).to_bits());
        }
    }
}

/// 奇数の行だけ、幅の余りだけ横にずれる。
#[test]
fn odd_rows_shift_the_dither_by_the_width() {
    for x in 0..8 {
        assert_eq!(bias(true, At { x, y: 1, z: 0 }, 6).to_bits(), bias(true, At { x: x + 2, y: 1, z: 0 }, 8).to_bits());
        assert_eq!(bias(true, At { x, y: 1, z: 0 }, 7).to_bits(), bias(true, At { x: x + 1, y: 1, z: 0 }, 8).to_bits());
        assert_eq!(bias(true, At { x, y: 2, z: 0 }, 6).to_bits(), bias(true, At { x, y: 2, z: 0 }, 8).to_bits());
    }
}

proptest::proptest! {
    #[test]
    fn a_full_chain_ends_at_one_texel(width in 1u32.., height in 1u32..) {
        let levels = super::level_count(0, sake_geom::Size { width, height });
        proptest::prop_assert_eq!(width.max(height) >> levels.saturating_sub(1), 1);
        proptest::prop_assert_eq!(super::level_count(levels, sake_geom::Size { width, height }), levels);
    }
}

proptest::proptest! {
    /// 同じ色の 2x2 は、どの 8 ビット以下の形式でも縮めて同じ画素。
    #[test]
    fn halving_a_flat_block_keeps_it(which in 0usize..17, pixel in proptest::prelude::any::<[u8; 8]>()) {
        let format = super::Format::ALL.get(which).copied().unwrap_or(super::Format::A8R8G8B8);
        let stride = usize::try_from(format.bytes()).unwrap_or(0);
        let kept = if format == super::Format::X8R8G8B8 { super::Format::A8R8G8B8 } else { format };
        let one = kept.encode(kept.decode(pixel.get(..stride).unwrap_or_default()), 0.5, super::Precision::Double);
        let one = one.get(..stride).unwrap_or_default();
        let four = one.repeat(4);
        let source = super::Image { format, width: 2, height: 2, pitch: format.bytes().saturating_mul(2), bytes: &four };
        let filter = super::Filter { kind: super::Kind::Box, mirror_u: false, mirror_v: false, mirror_w: false, dither: false };
        let made = super::load(source, format, sake_geom::Size { width: 1, height: 1 }, filter, 0);
        if format.narrow() {
            proptest::prop_assert_eq!(made.as_deref(), Some(one));
        }
    }

    #[test]
    fn colors_load_like_packed_pixels(bytes in proptest::collection::vec(any::<u8>(), 64..65), to in formats(), width in 1u32..5, height in 1u32..5, filter in filter()) {
        let format = Format::A8R8G8B8;
        let image = Image { format, width: 4, height: 4, pitch: 16, bytes: &bytes };
        let colors: Vec<[f32; 4]> = bytes.as_chunks::<4>().0.iter().map(|pixel| format.decode(pixel)).collect();
        let size = Size { width, height };
        let source = Colors { size: Size { width: 4, height: 4 }, colors: &colors };
        prop_assert_eq!(load_colors(source, to, size, filter, 0), load(image, to, size, filter, 0));
    }
}
