use proptest::prelude::*;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn operations_follow_the_table(command in 0..20_u32, private: bool, realtime: bool, bitset in prop_oneof![Just(0), any::<u32>()]) {
        let op = command | if private { 128 } else { 0 } | if realtime { 256 } else { 0 };
        let wake = |bitset| Ok(Operation::Wake { private, bitset });
        let wait = |bitset, deadline| Ok(Operation::Wait { private, bitset, deadline });
        let wanted = match command {
            _ if realtime && ![0, 9, 11, 13].contains(&command) => Err(Errno::NoCall),
            9 | 10 if bitset == 0 => Err(Errno::Invalid),
            1 => wake(u32::MAX),
            10 => wake(bitset),
            0 => wait(u32::MAX, Deadline::Length),
            9 => wait(bitset, if realtime { Deadline::Realtime } else { Deadline::Monotonic }),
            2..=8 | 11..=13 => Ok(Operation::Other),
            _ => Err(Errno::NoCall),
        };
        prop_assert_eq!(operation(Asked { op, bitset }), wanted);
    }

    /// 選ぶ位置は候補の中で、待ち始めた順は先頭を選ぶ。同じ種は同じ順を選ぶ。
    #[test]
    fn choices_stay_among_the_candidates(seed: u64, among in 0_usize..20) {
        let (mut first, mut again) = (Order::Shuffled(seed), Order::Shuffled(seed));
        for _ in 0..4 {
            let chosen = first.choose(among);
            prop_assert!(chosen < among.max(1));
            prop_assert_eq!(again.choose(among), chosen);
        }
        prop_assert_eq!(Order::Arrival.choose(among), 0);
    }

    #[test]
    fn choosing_the_first_keeps_every_candidate(list in proptest::collection::vec(any::<u8>(), 0..12), seed in any::<u64>()) {
        prop_assert_eq!(Order::Arrival.rotated(list.clone()), list.clone());
        let mut turned = Order::Shuffled(seed).rotated(list.clone());
        let mut sorted = list.clone();
        turned.sort_unstable();
        sorted.sort_unstable();
        prop_assert_eq!(turned, sorted);
    }

    /// 起こすのは、同じ列で印の重なる待ち手を一度ずつ。待ち始めた順なら先頭から、他の順でも数は同じ。
    #[test]
    fn waking_takes_each_matching_waiter_once(
        waits in prop::collection::vec((0..3_u8, 0..2_u64, 1..4_u32), 0..12),
        woken in (0..3_u8, 0..2_u64, 1..4_u32),
        wanted in prop_oneof![Just(0), Just(u32::MAX), 1..5_u32],
        seed: Option<u64>,
        left in 0..12_u32,
    ) {
        let key = |space: u8, address| Key { scope: Scope::Private(space), address };
        let mut waiters = Waiters::default();
        let mut model = Vec::new();
        for (who, (space, address, bitset)) in (0_u32..).zip(waits) {
            waiters.wait(key(space, address), Waiter { who, bitset });
            model.push((who, key(space, address), bitset));
        }
        waiters.leave(left);
        model.retain(|(who, ..)| *who != left);
        prop_assert!(!waiters.holds(left));
        let (space, address, bitset) = woken;
        let matching: Vec<u32> = model.iter().filter(|(_, waits, bits)| *waits == key(space, address) && bits & bitset != 0).map(|(who, ..)| *who).collect();
        let limit = if wanted.cast_signed() < 1 { 1 } else { usize::try_from(wanted).unwrap() };
        let mut order = seed.map_or(Order::Arrival, Order::Shuffled);
        let count = waiters.wake(key(space, address), Wake { wanted, bitset }, &mut order);
        let gone: Vec<u32> = model.iter().map(|(who, ..)| *who).filter(|who| !waiters.holds(*who)).collect();
        prop_assert_eq!(usize::try_from(count).unwrap(), matching.len().min(limit));
        prop_assert_eq!(gone.len(), matching.len().min(limit));
        prop_assert!(gone.iter().all(|who| matching.contains(who)));
        if seed.is_none() {
            prop_assert_eq!(&gone, &matching.iter().copied().take(limit).collect::<Vec<_>>());
        }
    }
}
