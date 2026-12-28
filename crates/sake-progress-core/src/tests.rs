use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;

use crate::api::{definitions, exports, functions};
use crate::debt::{Architecture, Ceilings, Side};
use crate::html::{html, plan};
use crate::history::{Sample, add, read, write};
use crate::lines::{product, refusal_kinds, refusing_places};
use crate::page::{Report, markdown};
use crate::percent;

fn names(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn exports_are_read_per_dll() {
    let mut found = BTreeMap::new();
    exports("exports: start\nKERNEL32.dll functions=0x2 names=0x2\n Beep\n Sleep\r\ngone.dll missing\n Stray\nexports: end\n", &mut found);
    assert_eq!(found, BTreeMap::from([("kernel32".to_owned(), names(&["Beep", "Sleep"]))]));
}

#[test]
fn definitions_drop_ordinals_and_aliases() {
    assert_eq!(definitions("LIBRARY a.dll\nEXPORTS\n abs\n _CIsin=sin @3\n\n; note\n"), names(&["abs", "_CIsin"]));
}

#[test]
fn test_items_and_comments_are_not_product_lines() {
    let source = "//! doc\n\n/// doc\nfn f() {\n    // note\n    g();\n}\n#[cfg(test)]\nmod tests {\n    fn h() {}\n}\n#[cfg(test)]\nmod more;\n#[test]\nfn t() {}\nstruct S;\n";
    assert_eq!(product(source).ok(), Some(4));
}

#[test]
fn sides_follow_dependencies() {
    let table = "[component.sake]\ndependencies = []\ncalculations = 2\n[component.a]\ndependencies = [\"b\"]\ncalculations = 3\n[component.b]\ndependencies = [\"sake\"]\n\
                 [component.c]\ndependencies = []\nhost_io = [\"src/x.rs\"]\n[component.d]\ndependencies = [\"sake\"]\ntest_only = true\n";
    let table = Architecture::read(table).ok().map(|table| {
        (table.side("sake"), table.side("a"), table.side("c"), table.side("d"), table.ceilings(), table.touches_host("c", "src/x.rs"))
    });
    let ceilings = Ceilings { calculations: 5, ..Ceilings::default() };
    assert_eq!(table, Some((Side::Shell, Side::Shell, Side::Pure, Side::Tool, ceilings, true)));
}

fn sample() -> impl Strategy<Value = Sample> {
    let count = || 0..100_000_usize;
    (("[0-9T:-]{16}", "[0-9a-f]{8}"), (count(), count(), count(), count(), count()), proptest::array::uniform6(0..1_000_000_usize)).prop_map(
        |((at, commit), (calculations, unexplained, unproven, swappable, trusted), [pure, shell, host, long_files, refusals, refusing_places])| Sample {
            at,
            commit,
            ceilings: Ceilings { calculations, unexplained, unproven, swappable, trusted },
            pure,
            shell,
            host,
            long_files,
            refusals,
            refusing_places,
        },
    )
}

proptest! {
    #[test]
    fn history_comes_back(samples in proptest::collection::vec(sample(), 0..8)) {
        prop_assert_eq!(read(&write(&samples)), Ok(samples));
    }

    #[test]
    fn adding_keeps_one_row_per_commit_in_time_order(samples in proptest::collection::vec(sample(), 1..8)) {
        let mut kept = Vec::new();
        for one in samples.iter().chain(samples.iter()) {
            add(&mut kept, one.clone());
        }
        let commits: BTreeSet<_> = kept.iter().map(|one| one.commit.clone()).collect();
        prop_assert_eq!(commits.len(), kept.len());
        let sorted = kept.is_sorted_by(|a, b| a.at <= b.at);
        prop_assert!(sorted);
    }

    #[test]
    fn the_report_is_built_for_any_history(history in proptest::collection::vec(sample(), 0..4)) {
        let page = markdown(&Report { history, ..Report::default() });
        prop_assert!(page.starts_with("# sake の進み具合"));

    }

    #[test]
    fn percent_stays_within_a_hundred(part in 0..10_000_usize, rest in 0..10_000_usize) {
        let within = percent(part, part.saturating_add(rest)).is_none_or(|percent| percent <= 100);
        prop_assert!(within);
    }

    #[test]
    fn implemented_never_exceeds_exported(ours in proptest::collection::btree_set("[a-d]{1,2}", 0..8), real in proptest::collection::btree_set("[a-d]{1,2}", 0..8)) {
        let counted = functions("x", &ours, &ours, Some(&real));
        prop_assert!(counted.implemented <= real.len() && counted.wide == counted.implemented);
    }
}

#[test]
fn refusals_are_counted_from_declarations_and_calls() {
    let source = "sake_core::cases! {\n    /// x\n    ACase {\n        One = \"一\",\n        Two = \"二\",\n    }\n}\nfn unsupported(a: u32) {}\n// unsupported(\nfn f() { unsupported(\"A\", ACase::One) }\n";
    assert_eq!((refusal_kinds(source), refusing_places(source)), (2, 1));
}

#[test]
fn the_plan_is_the_numbered_list_under_its_heading() {
    assert_eq!(plan("# x\n## これからの順番\n前置き\n1. 一\n2. 二\n## 次\n1. 三\n"), ["一", "二"]);
}

proptest! {
    #[test]
    fn the_html_page_escapes_the_plan(history in proptest::collection::vec(sample(), 0..4), step in "[<>&a-z]{0,12}") {
        let page = html(&Report { history, ..Report::default() }, std::slice::from_ref(&step));
        prop_assert!(page.starts_with("<!DOCTYPE html>"));
        let raw = step.contains('<') && page.contains(&format!("<li>{step}</li>"));
        prop_assert!(!raw);
    }
}

#[test]
fn a_table_with_a_retired_column_keeps_its_rows() {
    let old = "at\tcommit\tcalculations\tunexplained\tunproven\tswappable\ttrusted\twide_rows\tpure\tshell\thost\tlong_files\trefusals\trefusing_places\n\
               2026-12-26T10:59\t7060368e\t1\t2\t3\t4\t5\t6\t7\t8\t9\t10\t11\t12\n";
    let rows = read(old).map(|rows| rows.iter().map(|one| (one.ceilings.trusted, one.pure, one.refusing_places)).collect::<Vec<_>>());
    assert_eq!(rows, Ok(vec![(5, 7, 12)]));
}

#[test]
fn an_unreadable_row_is_an_error_and_not_dropped() {
    let table = write(&[Sample::default()]);
    assert!(read(&format!("{table}a\tb\n")).is_err());
    assert!(read("at\tcommit\nx\ty\n").is_err());
}

#[test]
fn the_history_kept_in_the_tree_is_readable() {
    let kept = include_str!("../../../docs/progress-history.tsv");
    assert_eq!(read(kept).map(|rows| rows.len()).ok(), kept.lines().count().checked_sub(1));
}
