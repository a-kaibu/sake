use super::{TL_BYTES, Unplaced, fixed, picked, screen, twice_area, unpicked, unplaced, vertex, vertices};
use sake_raster::fixed3d::fvf_stride;
use proptest::prelude::*;

#[test]
fn halves_and_the_ends_of_the_range() {
    assert_eq!(fixed(1.5f32.to_bits()), Some(3 << 31));
    assert_eq!(fixed((-0.25f32).to_bits()), Some(-(1 << 30)));
    assert_eq!(fixed(0x8000_0000), Some(0));
    assert_eq!(fixed(1), Some(0));
    assert_eq!(fixed(f32::from_bits((127 + 94) << 23).to_bits()), Some(1 << 126));
    assert_eq!(fixed(f32::from_bits((127 + 95) << 23).to_bits()), None);
    assert_eq!(fixed(f32::INFINITY.to_bits()), None);
    assert_eq!(fixed(f32::NAN.to_bits()), None);
}

#[test]
fn a_clockwise_square_has_a_positive_area() {
    let square = [[0.0, 0.0], [2.0, 0.0], [2.0, 3.0], [0.0, 3.0]];
    assert_eq!(twice_area(&square), Some(12 << 64));
    assert_eq!(twice_area(&[]), Some(0));
    assert_eq!(twice_area(&[[f32::NAN, 0.0], [1.0, 0.0], [0.0, 1.0]]), None);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn fixed_is_the_value_times_two_to_the_thirty_two(value in -1.0e9f32..1.0e9) {
        let exact = f64::from(value) * 4_294_967_296.0;
        let got = fixed(value.to_bits()).map(|fixed| fixed.to_string());
        prop_assert_eq!(got, Some(format!("{:.0}", exact.trunc() + 0.0)));
    }

    #[test]
    fn a_vertex_keeps_its_eight_words(words in prop::array::uniform8(any::<u32>()), short in 0..TL_BYTES) {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        let read = vertex(&bytes).map(|v| [v.at[0].to_bits(), v.at[1].to_bits(), v.z.to_bits(), v.rhw.to_bits(), v.color, v.specular, v.texture[0].to_bits(), v.texture[1].to_bits()]);
        prop_assert_eq!(read, Some(words));
        prop_assert!(vertex(&bytes[..short]).is_none());
    }

    #[test]
    fn the_first_vertices_are_read_and_a_short_row_is_refused(bytes in prop::collection::vec(any::<u8>(), 0..200), count in 0usize..8) {
        let read = vertices(&bytes, count);
        prop_assert_eq!(read.as_ref().map(Vec::len), (count.saturating_mul(TL_BYTES) <= bytes.len()).then_some(count));
        for (at, one) in read.unwrap_or_default().iter().enumerate() {
            prop_assert_eq!(Some(one.color), vertex(&bytes[at.saturating_mul(TL_BYTES)..]).map(|v| v.color));
        }
    }

    #[test]
    fn indices_pick_in_order_and_none_beyond(verts in prop::collection::vec(any::<u8>(), 0..6), picks in prop::collection::vec(0u16..8, 0..6), odd in any::<bool>()) {
        let mut bytes: Vec<u8> = picks.iter().flat_map(|pick| pick.to_le_bytes()).collect();
        if odd {
            bytes.push(0);
        }
        let expected: Option<Vec<u8>> = picks.iter().map(|pick| verts.get(usize::from(*pick)).copied()).collect();
        prop_assert_eq!(picked(&verts, &bytes), expected);
    }

    #[test]
    fn turning_a_triangle_over_negates_its_area(points in prop::array::uniform3(prop::array::uniform2(-4096.0f32..4096.0))) {
        let [a, b, c] = points;
        let forward = twice_area(&[a, b, c]);
        prop_assert_eq!(forward.and_then(i128::checked_neg), twice_area(&[a, c, b]));
        prop_assert_eq!(forward, twice_area(&[b, c, a]));
    }

    #[test]
    fn a_placed_vertex_of_any_form_reads_what_was_written(at in any::<[u32; 4]>(), normal in any::<[u32; 3]>(), colors in any::<[u32; 2]>(), texture in any::<[u32; 2]>(), bits in any::<[bool; 4]>()) {
        let [has_normal, has_color, has_specular, has_texture] = bits;
        let fvf = 0x02 | if has_normal { 0x10 } else { 0 } | if has_color { 0x40 } else { 0 } | if has_specular { 0x80 } else { 0 } | if has_texture { 0x100 } else { 0 };
        let [x, y, z, _] = at;
        let mut words = vec![x, y, z];
        words.extend(has_normal.then_some(normal).into_iter().flatten());
        words.extend(has_color.then_some(colors[0]));
        words.extend(has_specular.then_some(colors[1]));
        words.extend(has_texture.then_some(texture).into_iter().flatten());
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        prop_assert_eq!(bytes.len(), usize::try_from(fvf_stride(fvf)).unwrap_or(0));
        let expected = Unplaced {
            at: [x, y, z],
            normal: if has_normal { normal } else { [0; 3] },
            color: if has_color { colors[0] } else { 0xffff_ffff },
            specular: if has_specular { colors[1] } else { 0 },
            texture: if has_texture { texture } else { [0; 2] },
        };
        prop_assert_eq!(unplaced(&[bytes.clone(), bytes.clone()].concat(), fvf), Some(vec![expected; 2]));
        let short = &bytes[..bytes.len().saturating_sub(4)];
        prop_assert_eq!(unplaced(short, fvf), None);
    }

    #[test]
    fn a_screen_vertex_of_the_full_form_is_the_transformed_lit_vertex(words in prop::array::uniform8(any::<u32>())) {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        let read = screen(&bytes, 0x1c4).map(|read| read.iter().map(|v| [v.at[0].to_bits(), v.at[1].to_bits(), v.z.to_bits(), v.rhw.to_bits(), v.color, v.specular, v.texture[0].to_bits(), v.texture[1].to_bits()]).collect::<Vec<_>>());
        prop_assert_eq!(read, Some(vec![words]));
    }

    #[test]
    fn any_bytes_of_any_form_do_not_panic(bytes in prop::collection::vec(any::<u8>(), 0..200), fvf in 0u32..0x1000) {
        let _ = (unplaced(&bytes, fvf), screen(&bytes, fvf));
    }

    /// 番号の指さない頂点だけが、元の順で残る。範囲の外の番号と、半端なバイトは何も指さない。
    #[test]
    fn unpicked_vertices_are_the_rest(verts in prop::collection::vec(any::<u8>(), 0..8), picks in prop::collection::vec(0u16..10, 0..8), odd: bool) {
        let mut bytes: Vec<u8> = picks.iter().flat_map(|pick| pick.to_le_bytes()).collect();
        if odd {
            bytes.push(0);
        }
        let expected: Vec<u8> = verts.iter().zip(0u16..).filter(|(_, at)| !picks.contains(at)).map(|(vertex, _)| *vertex).collect();
        prop_assert_eq!(unpicked(&verts, &bytes), expected);
    }
}
