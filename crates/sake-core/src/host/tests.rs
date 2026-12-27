//! ホストの口の値の性質。失敗の番号は往復し、続きの識別はどの順に聞いても前より大きい。

use proptest::prelude::{ProptestConfig, any, prop, prop_assert, prop_assert_eq, prop_oneof, proptest};

use super::{HostError, InstanceId, Runs, StorageError, Work};

#[test]
fn a_resumed_run_has_a_later_identity() {
    let mut runs = Runs::default();
    assert_eq!(runs.next(), InstanceId::new(1));
    assert_eq!(runs.after(InstanceId::new(1)), InstanceId::new(2));
    assert_eq!(runs.after(InstanceId::new(7)), InstanceId::new(8));
    assert_eq!(runs.after(InstanceId::new(3)), InstanceId::new(9));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 番号から戻した失敗は同じ番号を返す。戻らない番号は、どの失敗の番号でもない。
    #[test]
    fn a_code_comes_back_as_the_error_that_gave_it(number in prop_oneof![0..12u32, any::<u32>()]) {
        let code = HostError::new(number);
        match StorageError::from_code(code) {
            Some(error) => prop_assert_eq!(error.code(), code),
            None => prop_assert!(StorageError::ALL.iter().all(|error| error.code() != code)),
        }
        prop_assert!(StorageError::ALL.iter().all(|error| StorageError::from_code(error.code()) == Some(*error)));
    }

    /// 識別は、これまでに返したどれよりも、保存した側の識別よりも大きい中で、一番小さい。
    #[test]
    fn identities_only_grow(asked in prop::collection::vec(prop::option::of(prop_oneof![0..20u64, 0..1_000_000u64]), 1..20)) {
        let mut runs = Runs::default();
        let mut greatest = 0;
        for saved in asked {
            let given = if let Some(saved) = saved { runs.after(InstanceId::new(saved)) } else { runs.next() };
            greatest = saved.unwrap_or(0).max(greatest).saturating_add(1);
            prop_assert_eq!(given.get(), greatest);
        }
    }

    /// どの順に合わせても同じで、欄は互いに混ざらず、上限を超えて戻らない。
    #[test]
    fn work_adds_up_in_any_order(works in prop::collection::vec((any::<u64>(), any::<u64>()), 0..6)) {
        let add = |all: Work, (steps, pixels): &(u64, u64)| all.and(Work { steps: *steps, pixels: *pixels });
        let forward = works.iter().fold(Work::steps(0), add);
        prop_assert_eq!(forward, works.iter().rev().fold(Work::steps(0), add));
        prop_assert_eq!(forward.steps, works.iter().fold(0, |sum: u64, (steps, _)| sum.saturating_add(*steps)));
        prop_assert_eq!(forward.pixels, works.iter().fold(0, |sum: u64, (_, pixels)| sum.saturating_add(*pixels)));
    }
}
