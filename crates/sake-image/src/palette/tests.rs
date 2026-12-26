//! パレットの試験。

use super::{BLACK, Nearest, Palette, Predefined, square};
use crate::Depth;

/// Windows の InitializePredefined の色の数と、色を順に 31 倍して足した指紋。透明を足さない時と足す時 (guest/wicpalette.golden)。
const MEASURED: [(Predefined, (usize, u32), (usize, u32)); 11] = [
    (Predefined::BlackWhite, (2, 0xe0ff_ffff), (2, 0xe0ff_ffff)),
    (Predefined::Halftone8, (16, 0xcfbd_78bc), (17, 0x27f1_9ec4)),
    (Predefined::Halftone27, (28, 0x5306_3fa1), (29, 0x0dc1_b47f)),
    (Predefined::Halftone64, (72, 0xb2a2_19e0), (73, 0xa1a1_2220)),
    (Predefined::Halftone125, (126, 0x2a4c_ac60), (127, 0x1f48_dfa0)),
    (Predefined::Halftone216, (224, 0xab58_2c44), (225, 0xbfad_5c3c)),
    (Predefined::Halftone252, (252, 0x08af_7d5a), (253, 0x0d40_2de6)),
    (Predefined::Halftone256, (256, 0x2ad1_ca80), (256, 0x2ad1_ca81)),
    (Predefined::Gray4, (4, 0x15ff_feaa), (4, 0x15ff_feaa)),
    (Predefined::Gray16, (16, 0xf147_f888), (16, 0xf147_f888)),
    (Predefined::Gray256, (256, 0x1a7f_8080), (256, 0x1a7f_8080)),
];

/// 測定用のゲストと同じ指紋。
pub(super) fn mark(palette: &Palette) -> (usize, u32) {
    let hash = palette.colors().iter().fold(0_u32, |hash, &color| hash.wrapping_mul(31).wrapping_add(color));
    (palette.colors().len(), hash)
}

#[test]
fn predefined_palettes_are_the_measured_ones() {
    for (kind, opaque, transparent) in MEASURED {
        assert_eq!(mark(&Palette::predefined(kind, false)), opaque, "{kind:?}");
        assert_eq!(mark(&Palette::predefined(kind, true)), transparent, "{kind:?}");
        assert_eq!(Palette::predefined(kind, true).kind(), Some(kind));
    }
}

#[test]
fn custom_palettes_hold_up_to_256_colors() {
    for count in [0, 1, 255, 256] {
        let palette = Palette::custom(vec![0x1234_5678; count]).unwrap();
        assert_eq!((palette.colors().len(), palette.kind()), (count, None));
    }
    assert_eq!(Palette::custom(vec![0; 257]), None);
}

#[test]
fn properties_follow_the_colors() {
    let properties = |colors: &[u32]| {
        let palette = Palette::custom(colors.to_vec()).unwrap();
        (palette.is_black_white(), palette.is_gray(), palette.has_alpha())
    };
    assert_eq!(properties(&[]), (false, true, false));
    assert_eq!(properties(&[0xff00_0000, 0xffff_ffff]), (true, true, false));
    assert_eq!(properties(&[0xffff_ffff, 0xff00_0000]), (true, true, false));
    assert_eq!(properties(&[0xff00_0000]), (false, true, false));
    assert_eq!(properties(&[0xff10_1010, 0xff80_8080, 0xfff0_f0f0]), (false, true, false));
    assert_eq!(properties(&[0xff00_0000, 0x00ff_ffff]), (false, false, true));
    assert_eq!(properties(&[0xff10_2030, 0xffff_ffff]), (false, false, false));
}

#[test]
fn indices_past_the_palette_are_black() {
    let pixels = Palette::custom(vec![0x8010_2030]).unwrap().pixels();
    assert_eq!((pixels.len(), pixels[0], pixels[1], pixels[255]), (256, [0x30, 0x20, 0x10, 0x80], BLACK, BLACK));
}

#[test]
fn nearest_colors_match_a_plain_search() {
    let palette = Palette::predefined(Predefined::Halftone27, true);
    for depth in [Depth::One, Depth::Two, Depth::Four, Depth::Eight] {
        let table = Nearest::new(&palette, depth);
        let colors = palette.colors().get(..1 << depth.bits()).unwrap_or(palette.colors());
        for color in 0..4096_u32 {
            let [r, g, b] = [8, 4, 0].map(|shift| u8::try_from(color >> shift & 15).unwrap() * 17);
            let far = |color: &u32| {
                let [blue, green, red, alpha] = color.to_le_bytes();
                square(alpha, 255) + square(red, r) + square(green, g) + square(blue, b)
            };
            let near = colors.iter().map(far).min().unwrap();
            let expected = colors.iter().position(|color| far(color) == near).unwrap();
            // 下の 4 ビットと透明度は答えを変えない。
            assert_eq!(usize::from(table.index([b, g & 0xf0, r | 0x0f, 0])), expected);
        }
    }
}

proptest::proptest! {
    /// 色の並びのパレットは 256 色まで持ち、性質は色の並べ方に依らない。
    #[test]
    fn custom_palettes_keep_their_colors_in_any_order(colors in proptest::collection::vec(proptest::sample::select(vec![0_u32, 0xff00_0000, 0xffff_ffff, 0xff80_8080, 0xff01_0203, 0x8080_8080]), 0..300)) {
        let made = Palette::custom(colors.clone());
        proptest::prop_assert_eq!(made.is_some(), colors.len() <= 256);
        let Some(palette) = made else { return Ok(()) };
        proptest::prop_assert_eq!(palette.colors(), &colors[..]);
        let turned = Palette::custom(colors.iter().rev().copied().collect()).unwrap();
        let told = |palette: &Palette| (palette.is_black_white(), palette.is_gray(), palette.has_alpha());
        proptest::prop_assert_eq!(told(&palette), told(&turned));
        // 灰色は不透明な色だけ。白黒は不透明な灰色の 2 色。
        proptest::prop_assert!(!(palette.is_gray() && palette.has_alpha()));
        if palette.is_black_white() {
            proptest::prop_assert!(palette.is_gray() && palette.colors().len() == 2);
        }
    }

    /// 決まったパレットは 256 色までで、透明を足すと終わりが透明な黒になる (白黒と灰色は足さない)。
    #[test]
    fn predefined_palettes_end_with_clear_when_asked(at in 0..MEASURED.len(), transparent: bool) {
        let (kind, ..) = MEASURED[at];
        let palette = Palette::predefined(kind, transparent);
        proptest::prop_assert!(palette.colors().len() <= 256);
        proptest::prop_assert_eq!(palette.colors().last() == Some(&0), transparent && kind.cube().is_some());
        proptest::prop_assert_eq!(palette.is_gray(), kind.cube().is_none());
    }
}
