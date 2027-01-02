use sake_raster::geom::Size;
use super::{Behavior, HARDWARE, MIXED, PUREDEVICE, SOFTWARE, behavior, mode_at, settled_view, single_precision};
use proptest::collection::vec;
use proptest::prelude::{ProptestConfig, any, prop_assert, prop_assert_eq, proptest};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn one_kind_of_vertex_processing_is_chosen(flags in any::<u32>()) {
        let chosen = [SOFTWARE, HARDWARE, MIXED].into_iter().filter(|bit| flags & bit != 0).count();
        let pure = flags & PUREDEVICE != 0;
        let answer = behavior(flags);
        prop_assert_eq!(answer == Behavior::Refused, chosen != 1);
        prop_assert_eq!(answer == Behavior::Accepted, chosen == 1 && (!pure || flags & HARDWARE != 0));
    }

    #[test]
    fn an_accepted_viewport_stays_in_the_target(x in 0u32..40, y in 0u32..40, width in 0u32..40, height in 0u32..40, near in 0.0f32..1.0, far in 0.0f32..1.0) {
        let words = [x, y, width, height, near.to_bits(), far.to_bits()];
        let made = settled_view(words, Size { width: 32, height: 24 });
        prop_assert_eq!(made.is_some(), x.saturating_add(width) <= 32 && y.saturating_add(height) <= 24);
        if let Some(made) = made {
            prop_assert_eq!(&made[..5], &words[..5]);
            prop_assert!(f32::from_bits(made[5]) >= near);
        }
    }

    #[test]
    fn only_the_precision_bits_are_cleared(control in any::<u16>()) {
        let made = single_precision(control);
        prop_assert_eq!(made & 0x0300, 0);
        prop_assert_eq!(made | (control & 0x0300), control);
    }

    #[test]
    fn each_mode_is_listed_in_both_formats(modes in vec(any::<[u32; 3]>(), 0..6), index in 0u32..16) {
        let listed: Vec<[u32; 4]> = [22, 23].into_iter().flat_map(|format| modes.iter().map(move |&[width, height, rate]| [width, height, rate, format])).collect();
        prop_assert_eq!(mode_at(&modes, index), usize::try_from(index).ok().and_then(|index| listed.get(index).copied()));
    }
}
