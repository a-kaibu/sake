use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_raster::geom::Size;

use super::Device;
use crate::d3d9::state::State;

fn device(behavior: u32, focus: u32, chain: u32, depth: Option<u32>, target: u32, implied: &[u32]) -> Device {
    let implied: BTreeMap<u32, u32> = (0..).zip(implied.iter().copied()).collect();
    let state = State::new(depth.is_some(), Size { width: 4, height: 4 });
    Device { factory: 1, creation: [0, 1, focus, behavior], chain, depth, target, clip_status: [0; 2], palettes: BTreeMap::new(), gamma: Box::default(), implied, counting: BTreeMap::new(), state, lost: false, used_interval_one: false }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 焦点の窓と頂点の計算の有無は、作ったときの値から出る。
    #[test]
    fn the_focus_and_behavior_come_from_the_creation_words(behavior in prop_oneof![0u32..0x80, any::<u32>()], focus in any::<u32>()) {
        let made = device(behavior, focus, 2, None, 3, &[]);
        prop_assert_eq!(made.focus(), focus);
        prop_assert_eq!(made.hardware_vertices(), behavior.checked_div(0x40).is_some_and(|quotient| quotient.rem_euclid(2) == 1));
    }

    /// 装置は自分のスワップチェーン・深度の面・描く先・FVF の宣言を留める。
    #[test]
    fn a_device_pins_what_it_binds(chain in any::<u32>(), depth in any::<Option<u32>>(), target in any::<u32>(), implied in prop::collection::vec(any::<u32>(), 0..3)) {
        let pinned = device(0x40, 0, chain, depth, target, &implied).pinned();
        let mut wanted = vec![chain, target];
        wanted.extend(depth);
        wanted.extend(implied);
        wanted.sort_unstable();
        let mut found = pinned;
        found.sort_unstable();
        prop_assert_eq!(found, wanted);
    }
}
