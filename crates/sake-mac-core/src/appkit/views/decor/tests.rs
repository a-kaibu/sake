use proptest::prelude::*;

use super::Screen;
use crate::appkit::views::{Child, Kind};

proptest! {
    #[test]
    fn a_layer_is_the_one_given(at in 1..1000_u64, layer in 1..1000_u64) {
        let mut screen = Screen::default();
        prop_assert_eq!(screen.layer(at), None);
        prop_assert!(!screen.give_layer(at, layer));
        screen.place(at, Kind::View);
        prop_assert_eq!(screen.layer(at), Some(0));
        let given = screen.give_layer(at, layer);
        prop_assert!(given);
        prop_assert!(!screen.give_layer(at, layer.wrapping_add(1)));
        prop_assert_eq!(screen.layer(at), Some(layer));
        let child = at.wrapping_add(1000);
        screen.place(child, Kind::View);
        let added = screen.add(Child { parent: at, child });
        prop_assert!(added);
        prop_assert_eq!(screen.layer(child), Some(0));
    }
}
