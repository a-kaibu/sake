use sake_ordered::BTreeMap;

use proptest::prelude::*;

use super::{Changed, LOCKED_LIMIT, Marks, Pages};
use crate::memory::pages::PAGE;

/// 始めの番地とページの数から。
fn pages(first: u32, count: u32) -> Pages {
    Pages { first, end: first.saturating_add(count.saturating_mul(PAGE)) }
}

/// 印への一回の呼び出し。番地はページの番号で持つ。
#[derive(Clone, Copy, Debug)]
enum Call {
    Changed { at: u32, count: u32, execute: bool, faults: bool },
    Forget { at: u32, count: u32 },
    Lock { at: u32, count: u32 },
    Unlock { at: u32, count: u32 },
}

/// ページの番号と数。上限 ([`LOCKED_LIMIT`]) を超える長い並びも混ぜる。
fn span() -> impl Strategy<Value = (u32, u32)> {
    (0u32..64, prop_oneof![4 => 1u32..6, 1 => 30u32..50])
}

fn call() -> impl Strategy<Value = Call> {
    prop_oneof![
        (span(), any::<bool>(), any::<bool>()).prop_map(|((at, count), execute, faults)| Call::Changed { at, count, execute, faults }),
        span().prop_map(|(at, count)| Call::Forget { at, count }),
        span().prop_map(|(at, count)| Call::Lock { at, count }),
        span().prop_map(|(at, count)| Call::Unlock { at, count }),
    ]
}

/// ページの番号ごとの (実行だけ, 留めた) の表。
#[derive(Default)]
struct Plain(BTreeMap<u32, (bool, bool)>);

impl Plain {
    fn apply(&mut self, call: Call) -> Option<bool> {
        match call {
            Call::Changed { at, count, execute, faults } => {
                for page in at..at.saturating_add(count) {
                    let row = self.0.entry(page).or_default();
                    row.0 = execute;
                    row.1 &= !faults;
                }
                None
            }
            Call::Forget { at, count } => {
                for page in at..at.saturating_add(count) {
                    self.0.remove(&page);
                }
                None
            }
            Call::Lock { at, count } => {
                let mut after = self.0.clone();
                for page in at..at.saturating_add(count) {
                    after.entry(page).or_default().1 = true;
                }
                let fits = after.values().filter(|row| row.1).count() <= LOCKED_LIMIT;
                if fits {
                    self.0 = after;
                }
                Some(fits)
            }
            Call::Unlock { at, count } => {
                let held = (at..at.saturating_add(count)).all(|page| self.0.get(&page).is_some_and(|row| row.1));
                if held {
                    for page in at..at.saturating_add(count) {
                        self.0.entry(page).or_default().1 = false;
                    }
                }
                Some(held)
            }
        }
    }

    fn execute(&self, page: u32) -> bool {
        self.0.get(&page).is_some_and(|row| row.0)
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn calls_match_the_plain_table(calls in proptest::collection::vec(call(), 0..40), from in 0u32..64, length in 1u32..64) {
        let (mut marks, mut plain) = (Marks::default(), Plain::default());
        for call in calls {
            let got = match call {
                Call::Changed { at, count, execute, faults } => {
                    marks.changed(pages(at.saturating_mul(PAGE), count), Changed { execute, faults });
                    None
                }
                Call::Forget { at, count } => {
                    marks.forget(pages(at.saturating_mul(PAGE), count));
                    None
                }
                Call::Lock { at, count } => Some(marks.lock(pages(at.saturating_mul(PAGE), count))),
                Call::Unlock { at, count } => Some(marks.unlock(pages(at.saturating_mul(PAGE), count))),
            };
            prop_assert_eq!(got, plain.apply(call));
            let head = plain.execute(from);
            let change = (from.saturating_add(1)..from.saturating_add(length)).find(|&page| plain.execute(page) != head).unwrap_or(from.saturating_add(length));
            prop_assert_eq!(marks.execute_run(&(from.saturating_mul(PAGE)..from.saturating_add(length).saturating_mul(PAGE))), (head, change.saturating_mul(PAGE)));
        }
    }
}

#[test]
fn marks_follow_the_protection() {
    let mut marks = Marks::default();
    marks.changed(pages(0x2000, 2), Changed { execute: true, faults: false });
    assert_eq!([marks.execute_run(&(0x1000..0x9000)), marks.execute_run(&(0x2000..0x9000)), marks.execute_run(&(0x3000..0x4000)), marks.execute_run(&(0x4000..0x9000))], [(false, 0x2000), (true, 0x4000), (true, 0x4000), (false, 0x9000)]);
    assert!(marks.lock(pages(0x2000, 3)));
    marks.changed(pages(0x2000, 1), Changed { execute: false, faults: false });
    assert_eq!(marks.execute_run(&(0x2000..0x9000)), (false, 0x3000));
    marks.changed(pages(0x3000, 1), Changed { execute: false, faults: true });
    assert!(!marks.unlock(pages(0x2000, 3)));
    marks.forget(pages(0x4000, 1));
    assert_eq!([marks.unlock(pages(0x2000, 1)), marks.unlock(pages(0x3000, 1)), marks.unlock(pages(0x4000, 1))], [true, false, false]);
}

#[test]
fn locks_are_counted_by_page() {
    let mut marks = Marks::default();
    let limit = u32::try_from(LOCKED_LIMIT).expect("小さい数");
    assert!(!marks.lock(pages(0x1000, limit.saturating_add(1))));
    assert!(marks.lock(pages(0x1000, limit)));
    assert!(marks.lock(pages(0x1000, limit)));
    assert!(!marks.lock(pages(0x100_0000, 1)));
    assert!(!marks.unlock(pages(0x1000, limit.saturating_add(1))));
    assert!(marks.unlock(pages(0x1000, 1)));
    assert!(!marks.unlock(pages(0x1000, 1)));
    assert!(marks.lock(pages(0x100_0000, 1)));
}
