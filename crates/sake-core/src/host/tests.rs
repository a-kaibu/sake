//! ホストの口の値の性質。失敗の番号は往復し、続きの識別はどの順に聞いても前より大きい。

use core::time::Duration;
use proptest::prelude::{Just, ProptestConfig, any, prop, prop_assert, prop_assert_eq, prop_oneof, proptest};

use super::{HostError, InstanceId, Instant, Runs, StorageError, WallClock, Work};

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

    /// Unix の時刻を広い整数のナノ秒で検算する。1970 年より前の切り捨ては Unix 側だけ。
    #[test]
    fn unix_time_preserves_every_tick_after_the_epoch(
        utc in prop_oneof![any::<u64>(), WallClock::EPOCH_1970 - 2..=WallClock::EPOCH_1970 + 2, Just(u64::MAX)],
        bias in any::<i32>(),
    ) {
        let wall = WallClock { utc, bias };
        let elapsed = wall.since_unix_epoch();
        let nanos = u128::from(utc).wrapping_mul(100);
        prop_assert_eq!(elapsed.as_nanos(), nanos.saturating_sub(11_644_473_600_000_000_000));
        prop_assert_eq!(WallClock::from_unix_time(elapsed, bias), WallClock { utc: utc.max(WallClock::EPOCH_1970), bias });
    }

    #[test]
    fn unix_time_discards_only_partial_ticks_and_saturates(
        seconds in prop_oneof![0..4_000_000_000_u64, any::<u64>(), Just(u64::MAX)],
        nanos in 0..1_000_000_000_u32,
    ) {
        let elapsed = Duration::new(seconds, nanos);
        let wall = WallClock::from_unix_time(elapsed, -540);
        let ticks = u128::from(WallClock::EPOCH_1970).wrapping_add(elapsed.as_nanos() / 100);
        prop_assert_eq!(u128::from(wall.utc), ticks.min(u128::from(u64::MAX)));
        prop_assert_eq!(wall.bias, -540);
    }

    #[test]
    fn virtual_time_keeps_the_bias_and_saturates(
        utc in prop_oneof![any::<u64>(), Just(u64::MAX - 1)],
        bias in any::<i32>(),
        nanos in prop_oneof![any::<u64>(), 0..300_u64],
    ) {
        let wall = WallClock { utc, bias }.at_virtual_time(Instant::from_nanos(nanos));
        let total = u128::from(utc).wrapping_mul(100).wrapping_add(u128::from(nanos));
        prop_assert_eq!(u128::from(wall.utc), (total / 100).min(u128::from(u64::MAX)));
        prop_assert_eq!(wall.bias, bias);
    }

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
