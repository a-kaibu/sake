use proptest::prelude::*;

use super::{Found, Node, Start, Way, node, walk};
use crate::template::Styles;

proptest! {
    /// 答えは止まる位置か、決まった代わり。
    #[test]
    fn the_answer_stops_or_falls_back(stops in proptest::collection::vec(any::<bool>(), 0..12), at in 0usize..12, back: bool) {
        let way = if back { Way::Previous } else { Way::Next };
        let any = stops.contains(&true);
        match walk(&stops, Start::Dialog, way) {
            Some(Found::At(place)) => prop_assert!(!back && (stops[place] || (!any && place == 0))),
            Some(Found::Nothing) => prop_assert!(back || stops.is_empty()),
            found => prop_assert!(false, "{found:?}"),
        }
        prop_assert_eq!(walk(&stops, Start::Unlisted, way).is_some(), any);
        if at < stops.len() {
            let others = stops.iter().enumerate().any(|(place, stop)| *stop && place != at);
            match walk(&stops, Start::Listed(at), way) {
                Some(Found::At(place)) => prop_assert!(stops[place] && place != at),
                Some(Found::Start) => prop_assert!(!others),
                found => prop_assert!(false, "{found:?}"),
            }
        }
    }

    /// 隠れたものは止まらず、隠れた親の中は並べない。
    #[test]
    fn a_hidden_parent_is_a_leaf_that_never_stops(style: u32, ex_style: u32) {
        let hidden = Styles { style: style & !0x1000_0000, ex_style };
        prop_assert_eq!(node(hidden), Node::Leaf { stop: false });
    }
}
