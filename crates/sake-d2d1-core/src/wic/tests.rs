use super::{Named, Source, Refused, Options, options, Asked};
use proptest::prelude::*;
use sake_geom::Size;
use sake_vector::form::Format;

/// 知る値と、その境と、整数の端が混ざる番号。
fn number() -> impl Strategy<Value = u32> {
    prop_oneof![0..5_u32, Just(11), Just(28), Just(65), Just(87), Just(88), any::<u32>()]
}

fn source() -> impl Strategy<Value = Source> {
    prop::sample::select(Source::ALL.to_vec())
}

/// guest/d2dwic.golden で測った表: 源、DXGI の形式、任せたときの透けの扱い、持てる透けの扱い。
const MEASURED: [(Source, u32, u32, &[u32]); 8] = [
    (Source::PremultipliedBgra, 87, 1, &[1, 3]),
    (Source::Bgra, 87, 2, &[1, 3]),
    (Source::Bgr, 87, 3, &[3]),
    (Source::PremultipliedRgba, 28, 1, &[1, 3]),
    (Source::Rgba, 28, 2, &[1, 3]),
    (Source::Rgb, 28, 3, &[3]),
    (Source::Alpha, 65, 2, &[1, 2]),
    (Source::DeepPremultipliedRgba, 11, 1, &[1, 3]),
];

#[test]
fn every_source_has_its_own_guid() {
    for one in Source::ALL {
        assert_eq!(Source::of(&one.guid()), Some(one));
    }
    assert_eq!(Source::of(&[0; 16]), None);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_bitmap_is_what_the_table_says(source in source(), format in number(), alpha in number()) {
        let &(_, code, left, held) = MEASURED.iter().find(|row| row.0 == source).unwrap();
        let taken = if alpha == 0 { left } else { alpha };
        let expected = if !held.contains(&taken) {
            Err(Refused::PixelFormat)
        } else if ![0, code].contains(&format) {
            Err(Refused::Argument)
        } else {
            Ok(Format { code, alpha: taken })
        };
        prop_assert_eq!(source.bitmap(Named { format, alpha }), expected);
    }

    #[test]
    fn lines_are_the_wide_product_or_refused(source in source(), width in prop_oneof![0..5_u32, any::<u32>()], height in prop_oneof![0..5_u32, any::<u32>()]) {
        let row = u128::from(width).strict_mul(u128::from(source.bytes()));
        let all = row.strict_mul(u128::from(height));
        let expected = match (u32::try_from(row), u32::try_from(all)) {
            (Ok(row), Ok(all)) => Ok((row, all)),
            _ => Err(Refused::Memory),
        };
        prop_assert_eq!(source.lines(Size { width, height }), expected);
    }
}

/// guest/d2dwic.golden の CopyPixels の行の幅: 幅 4 の源で 4 バイトの形式は 16、A8 は 4、64 ビットは 32。
#[test]
fn a_line_is_as_wide_as_the_record() {
    for one in Source::ALL {
        let stride: u32 = match one {
            Source::Alpha => 4,
            Source::DeepPremultipliedRgba => 32,
            Source::PremultipliedBgra | Source::Bgra | Source::Bgr | Source::PremultipliedRgba | Source::Rgba | Source::Rgb => 16,
        };
        assert_eq!(one.lines(Size { width: 4, height: 2 }), Ok((stride, stride.strict_mul(2))));
    }
}

proptest! {
    #[test]
    fn a_guid_names_its_source(source in source()) {
        prop_assert_eq!(Source::of(&source.guid()), Some(source));
    }
}

proptest! {
    /// 作れるのは色の文脈の無い、描けるか描く先の選択肢だけ。
    #[test]
    fn only_drawable_or_target_options_are_made(asked in 0u32..16, colors in 0u32..2) {
        let answer = options(Asked { options: asked, colors });
        prop_assert_eq!(answer == Options::Made, colors == 0 && asked < 4 && asked != 2);
        prop_assert!(colors == 0 || answer == Options::Unmeasured);
    }
}
