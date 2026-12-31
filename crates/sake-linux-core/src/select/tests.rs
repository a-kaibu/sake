use proptest::prelude::*;

use super::*;
use crate::time::SECOND;

fn sets() -> impl Strategy<Value = Sets> {
    any::<(bool, bool, bool)>().prop_map(|(read, write, except)| Sets { read, write, except })
}

fn form() -> impl Strategy<Value = Timeout> {
    prop_oneof![Just(Timeout::Micros32), Just(Timeout::Micros64), Just(Timeout::Nanos32), Just(Timeout::Nanos64)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn answers_are_among_the_asked(asked in sets(), returned in any::<u16>()) {
        let hit = asked.answered(returned);
        prop_assert!((!hit.read || asked.read) && (!hit.write || asked.write) && (!hit.except || asked.except));
        prop_assert_eq!(asked.any(), asked.events() != 0);
        prop_assert_eq!(asked.answered(asked.events()), asked);
        prop_assert_eq!(asked.answered(0x10), Sets { read: asked.read, ..Sets::default() });
        prop_assert_eq!(asked.answered(0x8), Sets { read: asked.read, write: asked.write, except: false });
    }

    #[test]
    fn sets_are_whole_words(count in 0..5_000_u32, word in prop_oneof![Just(4_usize), Just(8)]) {
        let len = length(count, word);
        let bits = len.saturating_mul(8);
        let count = usize::try_from(count).unwrap();
        prop_assert_eq!(len.checked_rem(word), Some(0));
        prop_assert!(bits >= count && bits < count.saturating_add(word.saturating_mul(8)));
    }

    #[test]
    fn sets_read_back(count in 0..200_u32, word in prop_oneof![Just(4_usize), Just(8)], chosen in prop::collection::btree_map(0..256_u32, sets(), 0..12)) {
        let len = length(count, word);
        let every: Vec<(u32, Sets)> = chosen.into_iter().filter(|(_, sets)| sets.any()).collect();
        let written = answers(len, &every);
        let ones: u64 = written.sets.iter().flatten().map(|byte| u64::from(byte.count_ones())).sum();
        prop_assert_eq!(written.count, ones);
        let [read, write, except] = &written.sets;
        let below: Vec<(u32, Sets)> = every.iter().copied().filter(|&(fd, _)| fd < count).collect();
        prop_assert_eq!(asked(count, [read, write, except]), below);
    }

    #[test]
    fn times_read_back(form in form(), left in 0..(1_u64 << 31).saturating_mul(SECOND), compat in any::<bool>()) {
        let bytes = form.remaining(left);
        prop_assert_eq!(bytes.len(), form.size());
        let unit = if matches!(form, Timeout::Micros32 | Timeout::Micros64) { 1_000 } else { 1 };
        prop_assert_eq!(form.nanos(&bytes, compat), Ok(left.checked_div(unit).unwrap().saturating_mul(unit)));
    }
}

#[test]
fn bad_times_are_refused() {
    let pair = |first: i32, second: i32| [first.to_le_bytes(), second.to_le_bytes()].concat();
    assert_eq!(Timeout::Micros32.nanos(&pair(0, 1_500_000), true), Ok(1_500_000_000));
    assert_eq!(Timeout::Micros32.nanos(&pair(1, -1), true), Err(Errno::Invalid));
    assert_eq!(Timeout::Micros32.nanos(&pair(-1, 0), true), Err(Errno::Invalid));
    assert_eq!(Timeout::Nanos32.nanos(&pair(0, 1_000_000_000), true), Err(Errno::Invalid));
    let wide = [0_u64.to_le_bytes(), (7_u64 << 32 | 5).to_le_bytes()].concat();
    assert_eq!(Timeout::Nanos64.nanos(&wide, true), Ok(5));
    assert_eq!(Timeout::Nanos64.nanos(&wide, false), Err(Errno::Invalid));
    assert_eq!(Timeout::Nanos32.nanos(&[0; 7], true), Err(Errno::Invalid));
}
