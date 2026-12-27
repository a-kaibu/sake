//! カーソルとアイコンの面の並びの、任意の値で成り立つ性質の試験。

use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};
use sake_gdi32_core::surface::Depth;
use sake_geom::{Point, Size};
use sake_raster::color::Rgb;

use super::{DibRefusal, Face, GroupRefusal, Faces, dib_faces, expanded, group_image, icon_image, mono_bit, shaded, static_extent, static_origin, packed_plane, plane_len, plane_row, tinted};

const W: Rgb = Rgb { red: 0xFF, green: 0xFF, blue: 0xFF };
const B: Rgb = Rgb { red: 0, green: 0, blue: 0 };

#[test]
fn planes_expand_from_the_top_bit() {
    // 幅 9 は 1 行 2 バイト。二行目は面に無いので黒。
    assert_eq!(expanded(&[0b1010_0000, 0b1000_0000], Size { width: 9, height: 2 }), [[W, B, W, B, B, B, B, B, W], [B; 9]].concat());
}

fn depth() -> impl Strategy<Value = Depth> {
    prop_oneof![Just(Depth::Indexed1), Just(Depth::Indexed4), Just(Depth::Indexed8)]
}

/// 一行のバイト数 (4 の倍数) の 32 行の面。
fn plane(depth: Depth) -> impl Strategy<Value = Vec<u8>> {
    let stride = usize::from(depth.bits()).saturating_mul(4);
    proptest::collection::vec(any::<u8>(), stride.saturating_mul(32))
}

/// 32x32 のカーソルの DIB と、下の行からの XOR の面と AND の面。
fn dib() -> impl Strategy<Value = (Depth, Vec<u8>, Vec<u8>, Vec<u8>)> {
    depth().prop_flat_map(|depth| {
        let colors = 1usize << depth.bits();
        (Just(depth), proptest::collection::vec(any::<u8>(), colors.saturating_mul(4)), plane(depth), proptest::collection::vec(any::<u8>(), 128)).prop_map(|(depth, table, xor, and)| {
            let mut dib = vec![0u8; 40];
            for (at, value) in [(0, 40u32), (4, 32), (8, 64)] {
                for (slot, byte) in dib.iter_mut().skip(at).zip(value.to_le_bytes()) {
                    *slot = byte;
                }
            }
            for (at, value) in [(12, 1u16), (14, depth.bits())] {
                for (slot, byte) in dib.iter_mut().skip(at).zip(value.to_le_bytes()) {
                    *slot = byte;
                }
            }
            dib.extend_from_slice(&table);
            dib.extend_from_slice(&xor);
            dib.extend_from_slice(&and);
            (depth, dib, xor, and)
        })
    })
}

fn rows_reversed(plane: &[u8], stride: usize) -> Vec<u8> {
    plane.chunks_exact(stride).rev().flatten().copied().collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 一つだけの像の組は、その項目の番号を指す。像の数が一つでないか、見出しが違えば断る。
    #[test]
    fn a_group_names_its_only_image(id in any::<u16>(), count in 0u16..4, kind in 0u16..4, reserved in 0u16..2, len in 0usize..24) {
        let mut group = Vec::new();
        for value in [reserved, kind, count, 32, 64, 1, 1, 0, 0, id] {
            group.extend_from_slice(&value.to_le_bytes());
        }
        group.truncate(len.min(group.len()));
        let expected = if group.len() < 20 || reserved != 0 || kind != 2 {
            Err(GroupRefusal::Broken)
        } else if count != 1 {
            Err(GroupRefusal::ManyImages)
        } else {
            Ok(id)
        };
        prop_assert_eq!(group_image(&group), expected);
    }

    /// 面は行の順だけが逆になり、色の面は色表の色を上の行の左から並べる。
    #[test]
    fn cursor_faces_come_out_top_down((depth, dib, xor, and) in dib()) {
        let faces = dib_faces(&dib, depth);
        let Ok(faces) = faces else {
            prop_assert!(false, "{faces:?}");
            return Ok(());
        };
        prop_assert_eq!(&faces.and, &rows_reversed(&and, 4));
        match faces.xor {
            Face::Mono(plane) => {
                prop_assert_eq!(depth, Depth::Indexed1);
                prop_assert_eq!(plane, rows_reversed(&xor, 4));
            }
            Face::Color(colors) => {
                prop_assert_eq!(colors.len(), 1024);
                let stride = usize::from(depth.bits()).saturating_mul(4);
                let first = xor.chunks_exact(stride).next_back().and_then(|row| row.first()).copied();
                let index = first.map(|byte| if depth == Depth::Indexed4 { usize::from(byte >> 4) } else { usize::from(byte) });
                let quad = index.and_then(|index| dib.get(40usize.saturating_add(index.saturating_mul(4))..)).and_then(|rest| rest.first_chunk::<4>());
                let expected = quad.map(|[blue, green, red, _]| u32::from_le_bytes([*blue, *green, *red, 0]));
                prop_assert_eq!(colors.first().copied(), expected);
            }
            Face::Solid(colors) => prop_assert!(false, "色の表の DIB がアルファを持つ {}", colors.len()),
        }
    }

    /// 足りない DIB は断り、形の違う見出しは `Shape`。
    #[test]
    fn a_cut_cursor_dib_is_refused((depth, dib, _xor, _and) in dib(), cut in 1usize..200) {
        let short = dib.len().saturating_sub(cut);
        let refused = dib_faces(dib.get(..short).unwrap_or(&[]), depth);
        prop_assert!(matches!(refused, Err(DibRefusal::Short | DibRefusal::Shape)), "{refused:?}");
        let mut wide = dib;
        if let Some(byte) = wide.get_mut(4) {
            *byte = 33;
        }
        prop_assert_eq!(dib_faces(&wide, depth), Err(DibRefusal::Shape));
    }

    /// 詰めた面を広げると、0 でない画素は白、0 の画素は黒。
    #[test]
    fn packed_planes_expand_back(width in 1u32..40, height in 1u32..8, seed in proptest::collection::vec(0u32..3, 320)) {
        let size = Size { width, height };
        let pixels: Vec<u32> = seed.into_iter().take(usize::try_from(width.saturating_mul(height)).unwrap_or(0)).collect();
        let plane = packed_plane(&pixels, size);
        prop_assert_eq!(plane.len(), plane_len(size));
        prop_assert_eq!(plane.len(), usize::try_from(plane_row(width).saturating_mul(height)).unwrap_or(0));
        let expected: Vec<Rgb> = pixels.iter().map(|&pixel| if pixel == 0 { B } else { W }).collect();
        prop_assert_eq!(expanded(&plane, size), expected);
    }

    /// 色は画素の下の 3 バイト。
    #[test]
    fn texels_keep_their_low_three_bytes(texels in proptest::collection::vec(any::<u32>(), 0..8)) {
        let colors: Vec<u32> = tinted(&texels).iter().map(|color| u32::from_le_bytes([color.blue, color.green, color.red, 0])).collect();
        prop_assert_eq!(colors, texels.iter().map(|texel| texel & 0x00FF_FFFF).collect::<Vec<_>>());
    }
}

proptest! {
    #[test]
    fn mono_bits_read_the_packed_planes(width in 1u32..40, height in 1u32..8, seed in proptest::collection::vec(0u32..2, 320)) {
        let pixels: Vec<u32> = seed.iter().copied().cycle().take(usize::try_from(width.saturating_mul(height)).unwrap_or(0)).collect();
        let plane = packed_plane(&pixels, Size { width, height });
        for (index, pixel) in pixels.iter().enumerate() {
            let index = u32::try_from(index).unwrap_or(0);
            let at = Point { x: index.checked_rem(width).unwrap_or(0), y: index.checked_div(width).unwrap_or(0) };
            prop_assert_eq!(mono_bit(&plane, width, at), Some(*pixel != 0));
        }
        prop_assert_eq!(mono_bit(&plane, width, Point { x: width, y: 0 }), None);
        prop_assert_eq!(mono_bit(&plane, width, Point { x: 0, y: height }), None);
    }
}

/// アイコンの組の内容: (幅, 色のビット数, 像の番号) の項目。
fn icon_group(entries: &[(u8, u16, u16)]) -> Vec<u8> {
    let mut group = vec![0, 0, 1, 0];
    group.extend(u16::try_from(entries.len()).unwrap().to_le_bytes());
    for &(side, bits, id) in entries {
        group.extend([side, side, 0, 0, 1, 0]);
        group.extend(bits.to_le_bytes());
        group.extend([0; 4]);
        group.extend(id.to_le_bytes());
    }
    group
}

proptest! {
    #[test]
    fn an_icon_group_takes_the_most_colors(entries in proptest::collection::vec((prop_oneof![Just(16u8), Just(32)], prop_oneof![Just(1u16), Just(4), Just(8)], any::<u16>()), 0..6)) {
        let best = entries.iter().filter(|entry| entry.0 == 32).map(|entry| entry.1).max();
        match icon_image(&icon_group(&entries)) {
            Ok(id) => prop_assert!(entries.iter().any(|entry| entry.0 == 32 && Some(entry.1) == best && entry.2 == id)),
            Err(refusal) => prop_assert!(best.is_none() && refusal == GroupRefusal::Broken),
        }
    }

    #[test]
    fn icon_pixels_keep_the_background_under_the_mask(and in any::<bool>(), white in any::<bool>(), (red, green, blue) in any::<(u8, u8, u8)>(), x in 0u32..40, y in 0u32..32) {
        let faces = Faces { and: vec![if and { 0xFF } else { 0 }; 128], xor: Face::Mono(vec![if white { 0xFF } else { 0 }; 128]) };
        let old = Rgb { red, green, blue };
        let color = if white { W } else { B };
        let wanted = if and { Rgb { red: red ^ color.red, green: green ^ color.green, blue: blue ^ color.blue } } else { color };
        prop_assert_eq!(shaded(&faces, Point { x, y }, old), (x < 32).then_some(wanted));
    }
}

proptest! {
    #[test]
    fn icon_statics_wrap_the_icon_in_the_edge(edge in 0i32..8) {
        prop_assert_eq!(static_extent(edge), Size { width: edge.saturating_mul(2).saturating_add(32), height: edge.saturating_mul(2).saturating_add(32) });
    }

    #[test]
    fn centered_icons_take_half_of_the_spare_room(width in 0u32..200, height in 0u32..200, centered in any::<bool>()) {
        let found = static_origin(Size { width, height }, centered);
        if !centered {
            prop_assert_eq!(found, Some(Point { x: 0, y: 0 }));
        } else if width < 32 || height < 32 {
            prop_assert_eq!(found, None);
        } else {
            let at = found.unwrap();
            let half = |room: u32| room.cast_signed().saturating_sub(32) / 2;
            prop_assert!(at.x == half(width) && at.y == half(height));
        }
    }
}
