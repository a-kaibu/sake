use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};

use super::{dos_date_time_to_file_time, file_time_to_dos_date_time, system_time_to_file_time};
use crate::testing::process;

const IN: u32 = 0x1000;
const DATE: u32 = 0x2000;
const TIME: u32 = 0x3000;
const OUT: u32 = 0x4000;

fn memory() -> BTreeMap<u32, u8> {
    [IN, DATE, TIME, OUT].into_iter().flat_map(|base| (base..).take(16)).map(|at| (at, 0xEE)).collect()
}

fn word(memory: &BTreeMap<u32, u8>, at: u32) -> u32 {
    u32::from(u16::from_le_bytes([0u32, 1].map(|offset| *memory.get(&at.saturating_add(offset)).unwrap())))
}

proptest! {
    #[test]
    fn a_file_time_round_trips_through_dos(seconds in 0u64..4_000_000_000) {
        let (_kernel, id) = process();
        let mut memory = memory();
        // 1980 年 1 月 1 日から 2 秒の倍数。
        let ticks = 119_600_064_000_000_000u64.saturating_add(seconds.saturating_mul(20_000_000));
        for (at, byte) in (IN..).zip(ticks.to_le_bytes()) {
            memory.insert(at, byte);
        }
        let answer = file_time_to_dos_date_time(Guest::new(&mut memory, id), (Va::new(IN), Va::new(DATE), Va::new(TIME))).unwrap();
        if answer.value == 1 {
            let (date, time) = (word(&memory, DATE), word(&memory, TIME));
            let back = dos_date_time_to_file_time(Guest::new(&mut memory, id), (Number(date), Number(time), Va::new(OUT))).unwrap();
            prop_assert_eq!(back.value, 1);
            prop_assert_eq!(u64::from_le_bytes([0u32, 1, 2, 3, 4, 5, 6, 7].map(|offset| *memory.get(&OUT.saturating_add(offset)).unwrap())), ticks);
        } else {
            prop_assert_eq!(answer.error, Some(WinError::INVALID_PARAMETER));
        }
    }

    #[test]
    fn a_system_time_is_checked_before_it_is_written(year in 1600u16..30900, month in 0u16..14, day in 0u16..33, hour in 0u16..26) {
        let (_kernel, id) = process();
        let mut memory = memory();
        let bytes: Vec<u8> = [year, month, 0, day, hour, 0, 0, 0].into_iter().flat_map(u16::to_le_bytes).collect();
        for (at, byte) in (IN..).zip(bytes) {
            memory.insert(at, byte);
        }
        let answer = system_time_to_file_time(Guest::new(&mut memory, id), (Va::new(IN), Va::new(OUT))).unwrap();
        let written = [0u32, 1, 2, 3, 4, 5, 6, 7].iter().any(|offset| *memory.get(&OUT.saturating_add(*offset)).unwrap() != 0xEE);
        prop_assert_eq!(answer.value == 1, written);
        if (1..=28).contains(&day) && (1..=12).contains(&month) && hour < 24 && (1601..=30827).contains(&year) {
            prop_assert_eq!(answer.value, 1);
        }
    }
}
