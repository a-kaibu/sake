use proptest::prelude::*;

use super::{Picked, Screen, Wanted, pick};

fn language() -> impl Strategy<Value = u16> {
    prop_oneof![Just(0u16), Just(0x400), Just(0x800), Just(9), Just(0x409), Just(0x809), Just(0x411), Just(0x407), any::<u16>()]
}

proptest! {
    #[test]
    fn a_picked_language_is_listed_and_an_exact_one_wins(mut available in proptest::collection::vec(language(), 0..6), wanted in language(), screen in prop_oneof![Just(0x409u16), Just(0x411)]) {
        available.sort_unstable();
        available.dedup();
        let picked = pick(&available, Wanted(wanted), Screen(screen));
        match picked {
            Picked::At(at) => prop_assert!(at < available.len()),
            Picked::Missing => prop_assert!(!available.contains(&wanted) && !available.contains(&0)),
            Picked::Unmeasured => prop_assert!(screen != 0x409 && available.iter().any(|each| *each == 9 || *each == 0x409)),
        }
        if wanted != 0 && available.contains(&wanted) {
            prop_assert_eq!(picked, Picked::At(available.iter().position(|each| *each == wanted).expect("有ると確かめた")));
        }
    }
}

#[test]
fn the_measured_sets_pick_as_windows_does() {
    let en = Screen(0x409);
    for (available, wanted, expected) in [
        (&[0, 0x407, 0x409, 0x411][..], 0x40c, Picked::At(0)),
        (&[0x407, 0x411], 0x409, Picked::Missing),
        (&[0x407, 0x409], 0, Picked::At(1)),
        (&[0x411, 0x809], 0, Picked::At(0)),
        (&[9, 0x411], 0x809, Picked::At(0)),
        (&[0x411, 0x800], 0, Picked::At(0)),
        (&[0x411, 0x800], 0x800, Picked::At(1)),
        (&[7, 0x400], 0x400, Picked::At(1)),
        (&[7, 0x400], 0, Picked::At(0)),
    ] {
        assert_eq!(pick(available, Wanted(wanted), en), expected, "{available:x?} {wanted:x}");
    }
}
