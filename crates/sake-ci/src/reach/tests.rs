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
    assert!(["chosen-trials", "chosen-stages"].iter().all(|name| planned.get(name).is_some_and(String::is_empty)));
    assert!(!Reach::Pull.runs("sake-node::linux") && !Reach::Pull.runs("sake-node"));
    assert!(Reach::Pull.runs("sake::guests"));
    for event in ["push", "schedule", "workflow_dispatch", ""] {
        let mut planned = all();
        Reach::of(event).leave(&mut planned);
        assert_eq!(planned, all(), "{event}");
        assert!(Reach::of(event).runs("sake-node::linux"), "{event}");
    }
}

/// ci.yml のジョブ `name` の行。
fn job(name: &str) -> String {
    let ci = include_str!("../../../../.github/workflows/ci.yml");
    let head = format!("  {name}:");
    let next = |line: &&str| line.starts_with("  ") && !line.starts_with("   ");
    ci.lines().skip_while(|line| *line != head).skip(1).take_while(|line| !next(line)).collect::<Vec<_>>().join("\n")
}

#[test]
fn the_jobs_left_to_main_run_there() {
    // 毎時の run は ready でないので、main に任せたジョブが ready を条件にすると、どこでも走らない。
    for name in ["trials", "sake-windows"] {
        assert!(job(name).contains("needs.scope.outputs."), "{name}");
        assert!(!job(name).contains("outputs.ready"), "{name}");
    }
}

#[test]
fn main_splits_its_tests_into_fewer_jobs() {
    // 一組のビルドは二組ずつの main で何度も払う。run 53286745489 の 8,245 本は 6 組に収まる。
    assert!(8_245_usize.div_ceil(Reach::Main.tests_per_job()) <= 6);
    assert_eq!(Reach::Pull.tests_per_job(), 700);
}

proptest! {
    #[test]
    fn main_checks_everything_a_pull_request_checks(binary in "[a-z-]{1,12}(::[a-z]{1,8})?") {
        prop_assert!(Reach::Main.runs(&binary));
        prop_assert!(Reach::Main.swept() >= Reach::Pull.swept());
    }
}
