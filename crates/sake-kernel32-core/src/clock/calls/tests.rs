use crate::codepage::CodePage;
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};

use super::{Uptime, get_tick_count, get_tick_count64};
use super::{
    Clocked, Counting, PERFORMANCE_FREQUENCY, Wall, compare_file_time, file_time_to_local_file_time, file_time_to_system_time,
    get_local_time, get_system_time, get_system_time_as_file_time, get_time_zone_information, local_file_time_to_file_time,
    query_performance_counter, query_performance_frequency,
};
use crate::testing::process;

const IN: u32 = 0x1000;
const OUT: u32 = 0x2000;

fn memory(input: u64) -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (OUT..).take(200).map(|at| (at, 0xEE)).collect();
    for (at, byte) in (IN..).zip(input.to_le_bytes()) {
        memory.insert(at, byte);
    }
    memory
}

fn word(memory: &BTreeMap<u32, u8>, at: u32) -> u64 {
    u64::from_le_bytes([0u32, 1, 2, 3, 4, 5, 6, 7].map(|offset| *memory.get(&at.saturating_add(offset)).unwrap()))
}

proptest! {
    #[test]
    fn local_time_and_back_is_the_same_time(utc in any::<u64>(), bias in -900i32..900) {
        let (_kernel, id) = process();
        let mut memory = memory(utc);
        let wall = Wall { utc: 0, bias };
        file_time_to_local_file_time(Clocked { wall, page: CodePage::Japanese, guest: Guest::new(&mut memory, id) }, (Va::new(IN), Va::new(OUT))).unwrap();
        local_file_time_to_file_time(Clocked { wall, page: CodePage::Japanese, guest: Guest::new(&mut memory, id) }, (Va::new(OUT), Va::new(OUT))).unwrap();
        prop_assert_eq!(word(&memory, OUT), utc);
        let same = compare_file_time(Guest::new(&mut memory, id), (Va::new(IN), Va::new(OUT))).unwrap();
        prop_assert_eq!(same.value, 0);
    }

    #[test]
    fn only_times_below_the_sign_bit_have_a_calendar(ticks in any::<u64>()) {
        let (_kernel, id) = process();
        let mut memory = memory(ticks);
        let answer = file_time_to_system_time(Guest::new(&mut memory, id), (Va::new(IN), Va::new(OUT))).unwrap();
        prop_assert_eq!(answer.value == 1, ticks <= 0x7FFF_FFFF_FFFF_FFFF);
        prop_assert_eq!(answer.error, (ticks > 0x7FFF_FFFF_FFFF_FFFF).then_some(WinError::INVALID_PARAMETER));
    }

    #[test]
    fn the_wall_clock_is_written_in_each_form(utc in 0u64..0x0300_0000_0000_0000, bias in -900i32..900) {
        let (_kernel, id) = process();
        let mut memory = memory(0);
        let wall = Wall { utc, bias };
        let call = |memory: &mut BTreeMap<u32, u8>, function: fn(Clocked<'_>, (Va,)) -> _, at: u32| {
            function(Clocked { wall, page: CodePage::Japanese, guest: Guest::new(memory, id) }, (Va::new(at),))
        };
        call(&mut memory, get_system_time_as_file_time, OUT).unwrap();
        call(&mut memory, get_system_time, OUT.saturating_add(16)).unwrap();
        call(&mut memory, get_local_time, OUT.saturating_add(32)).unwrap();
        prop_assert_eq!(word(&memory, OUT), utc);
        let zone = call(&mut memory, get_time_zone_information, OUT).unwrap();
        prop_assert_eq!(zone.error, Some(WinError::SUCCESS));
        prop_assert_eq!(word(&memory, OUT).to_le_bytes()[..4].to_vec(), bias.to_le_bytes().to_vec());
    }

    #[test]
    fn the_counter_and_its_frequency_are_written(count in any::<u64>()) {
        let (_kernel, id) = process();
        let mut memory = memory(0);
        query_performance_counter(Counting { count, guest: Guest::new(&mut memory, id) }, (Va::new(OUT),)).unwrap();
        query_performance_frequency(Guest::new(&mut memory, id), (Va::new(OUT.saturating_add(9)),)).unwrap();
        prop_assert_eq!(word(&memory, OUT), count);
        prop_assert_eq!(word(&memory, OUT.saturating_add(9)), PERFORMANCE_FREQUENCY);
    }
}

struct Since(u64);

impl Uptime for Since {
    fn millis(&self) -> u64 {
        self.0
    }
}

proptest! {
    #[test]
    fn the_tick_counts_share_one_clock(millis in any::<u64>()) {
        let long = get_tick_count64(&mut Since(millis), ()).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        let short = get_tick_count(&mut Since(millis), ()).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        prop_assert_eq!(long.long(), Some(millis));
        prop_assert_eq!(short.long(), Some(millis % (1 << 32)));
        prop_assert_eq!((long.error, short.error), (None, None));
    }
}
