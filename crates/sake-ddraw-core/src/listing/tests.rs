use proptest::prelude::*;

use super::{Root, guid_of};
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
    fn a_record_says_its_length(root in root(), which in 0_usize..5, hal in prop::collection::vec(any::<u8>(), 0..300)) {
        let expected = match root {
            Root::First => 172,
            Root::Second => 204,
            Root::Third => 252,
        };
        for record in root.records(ALL[which], &hal) {
            prop_assert!(record.len() <= expected);
            prop_assert_eq!(record.get(..4), Some(&u32::try_from(expected).unwrap().to_le_bytes()[..]));
            if ALL[which] != Rasterizer::Hal && ALL[which] != Rasterizer::Tnl {
                prop_assert_eq!(record.len(), expected);
            }
        }
    }
}
