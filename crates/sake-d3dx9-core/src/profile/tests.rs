//! プロファイルの名前の性質。

use sake_shader::validate::Stage;
use proptest::prelude::*;

use super::{CAPS_WORDS, Profile, Versions, profile, sdk_matches};
use crate::samples::config;

/// 名前を決める語の番号: 版 2 つと 2.0 の能力。
const DECIDING: [usize; 7] = [49, 51, 62, 63, 64, 66, 68];

fn caps() -> impl Strategy<Value = [u32; CAPS_WORDS]> {
    let version = prop_oneof![Just(0u32), 0x0100u32..0x0500, any::<u32>()];
    let small = prop_oneof![0u32..40, any::<u32>()];
    (proptest::array::uniform32(any::<u32>()), version.clone(), version, proptest::array::uniform5(small)).prop_map(|(noise, vertex, pixel, deciding)| {
        let mut caps = [0; CAPS_WORDS];
        caps.iter_mut().zip(noise.iter().cycle()).for_each(|(to, from)| *to = *from);
        caps[49] = 0xFFFE_0000 | (vertex & 0xFFFF);
        caps[51] = 0xFFFF_0000 | (pixel & 0xFFFF);
        for (at, value) in [62, 63, 64, 66, 68].into_iter().zip(deciding) {
            caps[at] = value;
        }
        caps
    })
}

proptest! {
    #![proptest_config(config())]

    /// 名前は版と 2.0 の能力の語だけで決まり、頂点は vs、画素は ps。
    #[test]
    fn only_the_listed_words_decide_the_name(caps in caps(), other in caps()) {
        let mut mixed = other;
        for at in DECIDING {
            mixed[at] = caps[at];
        }
        for (kind, start) in [(Stage::Vertex, "vs_"), (Stage::Pixel, "ps_")] {
            prop_assert_eq!(profile(&mixed, kind), profile(&caps, kind));
            prop_assert!(profile(&caps, kind).is_none_or(|name| name.text().starts_with(start)));
        }
    }

    /// 版の語の上の 16 ビットは見られない。
    #[test]
    fn the_high_half_of_the_version_is_ignored(caps in caps(), high in any::<u32>()) {
        let mut tagged = caps;
        tagged[49] = (tagged[49] & 0xFFFF) | (high & 0xFFFF_0000);
        tagged[51] = (tagged[51] & 0xFFFF) | (high & 0xFFFF_0000);
        for kind in [Stage::Vertex, Stage::Pixel] {
            prop_assert_eq!(profile(&tagged, kind), profile(&caps, kind));
        }
    }

    /// 2.0 の能力を増やしても、名前は下がらない (2_0 → 2_b → 2_a)。
    #[test]
    fn more_ability_never_lowers_the_name(caps in caps(), bits in any::<u32>(), temps in 0i32..40) {
        let mut more = caps;
        more[62] |= bits;
        more[66] |= bits;
        more[64] = more[64].cast_signed().max(temps).cast_unsigned();
        more[68] = more[68].cast_signed().max(temps).cast_unsigned();
        let rank = |name: Option<Profile>| match name {
            Some(Profile::Vs2a | Profile::Ps2a) => 2,
            Some(Profile::Ps2b) => 1,
            _ => 0,
        };
        for kind in [Stage::Vertex, Stage::Pixel] {
            prop_assert!(rank(profile(&more, kind)) >= rank(profile(&caps, kind)));
        }
    }
}

#[test]
fn every_name_is_listed_once_and_the_versions_are_checked() {
    for (number, name) in Profile::ALL.iter().enumerate() {
        assert_eq!(Profile::ALL.iter().position(|known| known.text() == name.text()), Some(number));
        assert_eq!(name.text().len(), 6);
    }
    assert!(sdk_matches(Versions { d3d: 32, d3dx: 35 }) && sdk_matches(Versions { d3d: 0x8000_0020, d3dx: 35 }) && !sdk_matches(Versions { d3d: 32, d3dx: 0x8000_0023 }));
}

proptest! {
    #![proptest_config(config())]

    /// 版は 32 と 35 の組だけが合い、Direct3D の側のデバッグの旗だけが無視される。
    #[test]
    fn one_pair_of_versions_matches(d3d in prop_oneof![30u32..35, (0u32..32).prop_map(|bit| 32 | 1 << bit), any::<u32>()], d3dx in prop_oneof![33u32..38, any::<u32>()], debug in any::<bool>()) {
        let flag = if debug { 0x8000_0000 } else { 0 };
        prop_assert_eq!(sdk_matches(Versions { d3d: d3d & 0x7FFF_FFFF | flag, d3dx }), (d3d & 0x7FFF_FFFF, d3dx) == (32, 35));
        prop_assert_eq!((sdk_matches(Versions { d3d, d3dx: 35 }), sdk_matches(Versions { d3d: 32 | flag, d3dx })), (d3d & 0x7FFF_FFFF == 32, d3dx == 35));
    }
}
