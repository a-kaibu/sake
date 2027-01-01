//! タイム ゾーンの関数の性質。

use proptest::prelude::*;
use sake_winapi::args::Number;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::{Zoned, get_dynamic_time_zone_information, get_time_zone_information_for_year, system_time_to_tz_specific_local_time, tz_specific_local_time_to_system_time};
use crate::codepage::CodePage;
use crate::testing::Bytes;

const FROM: u32 = 0x1_0000;
const TO: u32 = 0x2_0000;

struct Program {
    memory: Bytes,
    used: bool,
    last: Option<String>,
}

impl Zoned for Program {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }

    fn bias(&mut self) -> i32 {
        -540
    }

    fn page(&self) -> CodePage {
        CodePage::Japanese
    }

    fn zones_used(&mut self) -> &mut bool {
        &mut self.used
    }

    fn last_zone(&mut self) -> &mut Option<String> {
        &mut self.last
    }
}

proptest! {
    #[test]
    fn a_local_time_converts_there_and_back(hour in 10_u16..14, day in 2_u16..28) {
        let mut memory = Bytes::default();
        let time: Vec<u8> = [2026_u16, 6, 0, day, hour, 0, 0, 0].iter().flat_map(|field| field.to_le_bytes()).collect();
        memory.put(FROM, &time);
        memory.put(TO, &[0; 512]);
        let mut program = Program { memory, used: false, last: None };
        let args = (Va::new(0), Va::new(FROM), Va::new(TO));
        prop_assert!(system_time_to_tz_specific_local_time(&mut program, args).is_ok());
        prop_assert!(program.used);
        prop_assert_eq!(program.guest().read::<2>(Va::new(TO.saturating_add(8))).map(u16::from_le_bytes), Ok(hour.saturating_add(9)));
        prop_assert_eq!(tz_specific_local_time_to_system_time(&mut program, (Va::new(0), Va::new(TO), Va::new(FROM))), Ok(Answer::new(1)));
        prop_assert_eq!(program.guest().read::<2>(Va::new(FROM.saturating_add(8))).map(u16::from_le_bytes), Ok(hour));
        prop_assert_eq!(get_dynamic_time_zone_information(&mut program, (Va::new(TO),)), Ok(Answer::new(0)));
        prop_assert_eq!(get_time_zone_information_for_year(&mut program, (Number(2026), Va::new(0), Va::new(TO))), Ok(Answer::new(1)));
    }
}
