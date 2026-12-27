use super::*;
use proptest::prelude::*;
use sake_raster::geom::Size;

const PLAIN: Output<'static> = Output { colors: &[], ramp: None };

#[test]
fn a_depth_has_its_format() {
    assert_eq!(Depth::of(8), Depth::Indexed);
    assert_eq!(Depth::of(16), Depth::High);
    assert_eq!(Depth::of(32), Depth::True);
    assert_eq!(Depth::of(24), Depth::True);
    assert_eq!([Depth::Indexed, Depth::High, Depth::True].map(Depth::format), [Format::Indexed8, Format::Rgb565, Format::Rgb32]);
    for depth in [Depth::Indexed, Depth::High, Depth::True] {
        assert_eq!(depth.held(), depth != Depth::True);

    }
}

proptest! {
    #[test]
    fn a_ramp_maps_each_channel(colour in any::<u32>(), ramp in proptest::collection::vec(any::<u8>(), 1536)) {
        let [blue, green, red, rest] = colour.to_le_bytes();
        // 赤・緑・青の順に 512 バイトずつで、語の上のバイトは奇数番目。
        let high: Vec<u8> = ramp.iter().skip(1).step_by(2).copied().collect();
        let at = |channel: usize, value: u8| high.get(channel.wrapping_mul(256).wrapping_add(usize::from(value))).copied().unwrap();
        prop_assert_eq!(graded(colour, &ramp), Some(u32::from_le_bytes([at(2, blue), at(1, green), at(0, red), rest])));
        let out_of_reach = ramp.get(..1024).and_then(|short| graded(colour, short));
        prop_assert_eq!(out_of_reach, None);
    }

    #[test]
    fn a_565_colour_repeats_its_high_bits(value in 0u32..0x1_0000) {
        let shown = shown_colour(Format::Rgb565, value, &[]).unwrap();
        let [_, red, green, blue] = shown.to_be_bytes();
        prop_assert_eq!(u32::from(red >> 3), value >> 11);
        prop_assert_eq!(u32::from(green >> 2), (value >> 5) & 63);
        prop_assert_eq!(u32::from(blue >> 3), value & 31);
        prop_assert_eq!(red & 7, red >> 5);
        prop_assert_eq!(green & 3, green >> 6);
        prop_assert_eq!(blue & 7, blue >> 5);
    }

    #[test]
    fn the_window_shows_the_overlapping_part(left in -4i32..4, top in -4i32..4, width in 1i32..8, height in 1i32..8, pixel in any::<u32>()) {
        let plane = Plane::packed(Size { width: 4, height: 4 }, Format::Rgb32).unwrap();
        let source: Vec<u8> = core::iter::repeat_n(pixel.to_le_bytes(), 16).flatten().collect();
        let client = Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
        let mut out = vec![0xabu8; usize::try_from(width.saturating_mul(height).saturating_mul(4)).unwrap()];
        prop_assert_eq!(show(&mut out, client, (plane, &source), PLAIN), Some(()));
        let places = (top..client.bottom).flat_map(|y| (left..client.right).map(move |x| (x, y)));
        for ((x, y), got) in places.zip(out.as_chunks::<4>().0) {
            let inside = (0..4).contains(&x) && (0..4).contains(&y);
            let wanted = if inside { (pixel & 0x00ff_ffff).to_le_bytes() } else { [0xab; 4] };
            prop_assert_eq!(*got, wanted);
        }
    }
}

#[test]
fn unknown_pixels_are_refused() {
    assert_eq!(shown_colour(Format::Indexed8, 1, &[[1, 2, 3, 0]]), None);
    assert_eq!(shown_colour(Format::Indexed8, 0, &[[1, 2, 3, 0]]), Some(0x0001_0203));
    assert_eq!(shown_colour(Format::Argb4444, 0, &[]), None);
    let plane = Plane::packed(Size { width: 4, height: 4 }, Format::Rgb32).unwrap();
    assert_eq!(show(&mut [0; 4], Rect { left: 0, top: 0, right: 1, bottom: 1 }, (plane, &[]), PLAIN), None);
}
