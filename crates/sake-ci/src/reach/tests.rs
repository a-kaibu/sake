use std::collections::BTreeMap;

use proptest::prelude::*;

use super::{ON_MAIN, Reach};

#[test]
fn pull_requests_leave_the_long_jobs_and_the_node_tests_to_main() {
    let all = || ON_MAIN.iter().chain(&["test", "windows"]).map(|name| (*name, "true".to_owned())).collect::<BTreeMap<_, _>>();
    let mut planned = all();
    Reach::of("pull_request").leave(&mut planned);
    assert!(ON_MAIN.iter().all(|name| planned.get(name).is_some_and(|wanted| wanted == "false")));
    assert_eq!(planned.get("test").map(String::as_str), Some("true"));
    assert!(!Reach::Pull.runs("sake-node::linux") && !Reach::Pull.runs("sake-node"));
    assert!(Reach::Pull.runs("sake::guests"));
    for event in ["push", "schedule", "workflow_dispatch", ""] {
        let mut planned = all();
        Reach::of(event).leave(&mut planned);
        assert_eq!(planned, all(), "{event}");
        assert!(Reach::of(event).runs("sake-node::linux"), "{event}");
    }
}

proptest! {
    #[test]
    fn main_checks_everything_a_pull_request_checks(binary in "[a-z-]{1,12}(::[a-z]{1,8})?") {
        prop_assert!(Reach::Main.runs(&binary));
        prop_assert!(Reach::Main.swept() >= Reach::Pull.swept());
    }
}
