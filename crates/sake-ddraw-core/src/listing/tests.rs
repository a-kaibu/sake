use proptest::prelude::*;

use super::{Root, described, guid_of};
use crate::devices::Rasterizer;

const ALL: [Rasterizer; 5] = [Rasterizer::Rgb, Rasterizer::Mmx, Rasterizer::Hal, Rasterizer::Tnl, Rasterizer::Ramp];

fn root() -> impl Strategy<Value = Root> {
    prop_oneof![Just(Root::First), Just(Root::Second), Just(Root::Third)]
}

#[test]
fn each_root_lists_the_measured_devices() {
    assert_eq!(Root::First.listed(), [Rasterizer::Ramp, Rasterizer::Rgb, Rasterizer::Hal]);
    assert_eq!(Root::Second.listed(), [Rasterizer::Ramp, Rasterizer::Rgb, Rasterizer::Hal, Rasterizer::Mmx]);
    assert_eq!(Root::Third.listed(), [Rasterizer::Rgb, Rasterizer::Hal]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 挙げる装置のうち MMX でないものだけが、その GUID で見つかる。
    #[test]
    fn a_listed_device_is_found_by_its_guid(root in root(), which in 0_usize..5) {
        let rasterizer = ALL[which];
        let listed = root.listed().contains(&rasterizer) && rasterizer != Rasterizer::Mmx;
        prop_assert_eq!(root.find(guid_of(rasterizer)), listed.then_some(rasterizer));
    }

    #[test]
    fn other_bytes_find_nothing(root in root(), wanted in prop::array::uniform16(any::<u8>())) {
        prop_assume!(ALL.iter().all(|rasterizer| guid_of(*rasterizer) != wanted));
        prop_assert_eq!(root.find(&wanted), None);
    }

    /// 記述の長さは版で決まり、先頭の語が長さを言う。
    #[test]
    fn a_record_says_its_length(root in root(), which in 0_usize..5) {
        let expected = match root {
            Root::First => 172,
            Root::Second => 204,
            Root::Third => 252,
        };
        for record in root.records(ALL[which]) {
            prop_assert_eq!(record.len(), expected);
            prop_assert_eq!(record.get(..4), Some(&u32::try_from(expected).unwrap().to_le_bytes()[..]));
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 5 の装置は先頭の 6 つを面の記述に入れ、6 の装置は形式をそのまま渡す。
    #[test]
    fn texture_formats_follow_the_edition(formats in prop::collection::vec(prop::array::uniform32(any::<u8>()), 0..12)) {
        let third = super::texture_formats(crate::devices::Edition::Third, &formats);
        prop_assert_eq!(third.len(), formats.len());
        for (block, format) in third.iter().zip(&formats) {
            prop_assert_eq!(block.as_slice(), &format[..]);
        }
        let second = super::texture_formats(crate::devices::Edition::Second, &formats);
        prop_assert_eq!(second.len(), formats.len().min(6));
        for (block, format) in second.iter().zip(&formats) {
            prop_assert_eq!(block.len(), 108);
            prop_assert_eq!(block.get(72..104), Some(&format[..]));
            prop_assert_eq!(block.get(..8), Some(&[108, 0, 0, 0, 1, 0x10, 0, 0][..]));
            prop_assert_eq!(block.get(104..), Some(&[0, 0x10, 0, 0][..]));
        }
    }

    /// 名前と説明は NUL で終わり、途中に NUL が無く、装置ごとに違う。ソフトウェアの装置だけが Emulation と名乗る。
    #[test]
    fn descriptions_are_strings_of_their_own(one in prop::sample::select(ALL.to_vec()), two in prop::sample::select(ALL.to_vec())) {
        for text in described(one) {
            prop_assert_eq!(text.iter().position(|byte| *byte == 0), text.len().checked_sub(1));
            prop_assert_eq!(text.ends_with(b"Emulation\0"), !matches!(one, Rasterizer::Hal | Rasterizer::Tnl));
        }
        prop_assert_eq!(described(one)[0] == described(two)[0], one == two);
        prop_assert_eq!(described(one)[1] == described(two)[1], one == two);
    }
}
