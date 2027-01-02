use proptest::prelude::*;

use super::{Handlers, Moment, Registration};

proptest! {
    #[test]
    fn handlers_run_in_the_documented_order(registered in prop::collection::vec((0_u64..4, 0_u64..4, 0_u64..4), 0..8)) {
        let mut handlers = Handlers::default();
        for (prepare, parent, child) in &registered {
            handlers.add(Registration { prepare: *prepare, parent: *parent, child: *child });
        }
        let run = |moment| (0..).map_while(|index| handlers.nth(moment, index)).collect::<Vec<_>>();
        let mut prepare: Vec<u64> = registered.iter().map(|each| each.0).filter(|at| *at != 0).collect();
        prepare.reverse();
        prop_assert_eq!(run(Moment::Prepare), prepare);
        prop_assert_eq!(run(Moment::Parent), registered.iter().map(|each| each.1).filter(|at| *at != 0).collect::<Vec<_>>());
        prop_assert_eq!(run(Moment::Child), registered.iter().map(|each| each.2).filter(|at| *at != 0).collect::<Vec<_>>());
    }
}
