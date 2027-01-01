use proptest::prelude::*;

use super::{LATER, first_state, has_light_state, stage_default_sixth};
use crate::devices::{Edition, Rasterizer};
use crate::states::state_default;

#[test]
fn states_that_differ_from_the_seventh() {
    let both = |index| [Edition::Second, Edition::Third].map(|edition| first_state(edition, index));
    assert_eq!(both(4), [Some(0), Some(1)]);
    assert_eq!(both(29), [Some(1), Some(0)]);
    assert_eq!(both(12), [Some(13); 2]);
    assert_eq!(both(13), [Some(0xffff_ffff); 2]);
    assert_eq!(both(LATER), [Some(0xffff_ffff); 2]);
    assert_eq!([0, 256, usize::MAX].map(|index| first_state(Edition::Third, index)), [None; 3]);
    assert_eq!([Edition::Second, Edition::Third].map(|edition| [0, 1, 7, 8, 9].map(|index| has_light_state(edition, index))), [[false, true, true, false, false], [false, true, true, true, false]]);
}

fn edition() -> impl Strategy<Value = Edition> {
    prop_oneof![any::<u32>().prop_map(|counts| Edition::First { counts }), Just(Edition::Second), Just(Edition::Third)]
}

#[test]
fn only_texture_transform_flags_differ_in_the_sixth_stage_defaults() {
    assert_eq!((0..40).filter_map(|state| stage_default_sixth(state).map(|value| (state, value))).collect::<Vec<_>>(), [(24, 0xffff_ffff)]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// Direct3D 7 にも在る番号は、遠近と鏡面を除いて同じ既定か、使わない番号の全ビット。
    #[test]
    fn shared_states_keep_the_seventh_default(edition in edition(), index in 1usize..LATER) {
        let first = first_state(edition, index);
        prop_assert!(first.is_some() || state_default(Rasterizer::Rgb, index).is_none());
        if let (Some(first), Some(seventh)) = (first, state_default(Rasterizer::Rgb, index))
            && !matches!(index, 4 | 12 | 13 | 29 | 50 | 51 | 58..=63 | 96..=127 | 3 | 17 | 18 | 44 | 45 | 49 | 21 | 1 | 5 | 6 | 11 | 31 | 32 | 39 | 43 | 46)
        {
            prop_assert_eq!(first, seventh);
        }
    }

    /// 光の状態は 1 から 8 で、8 は Direct3D 6 だけ。段の状態は 24 だけが 7 と違う既定を持つ。
    #[test]
    fn light_and_stage_states_are_bounded(edition in edition(), index in prop_oneof![0usize..12, any::<usize>()], state in prop_oneof![0u32..40, any::<u32>()]) {
        let last = if edition == Edition::Third { 8 } else { 7 };
        prop_assert_eq!(has_light_state(edition, index), index != 0 && index <= last);
        prop_assert_eq!(stage_default_sixth(state), (state == 24).then_some(u32::MAX));
    }

    /// 描き方を変えない書き込みは、HAL の装置の DECALMASK と MODULATEMASK だけ。
    #[test]
    fn only_the_hardware_masks_are_ignored(index in 0u32..256, value: u32, hardware: bool) {
        let rasterizer = if hardware { Rasterizer::Hal } else { Rasterizer::Rgb };
        let followed = is_followed(rasterizer, crate::texels::Put { index, value });
        prop_assert_eq!(followed, !(hardware && index == 21 && (value == 5 || value == 6)));
    }
}
