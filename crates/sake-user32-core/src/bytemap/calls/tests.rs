//! バイトの写しの関数の性質。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_ordered::BTreeMap;
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{
    Copying, char_lower_a, char_lower_buff_a, char_lower_buff_w, char_lower_w, char_to_oem_a, char_to_oem_buff_a, char_upper_a, char_upper_buff_a, char_upper_buff_w,
    char_upper_w, oem_to_char_a, oem_to_char_buff_a,
};

const FROM: u32 = 0x0001_0000;
const TO: u32 = 0x0002_0000;

/// `FROM` に `bytes`、`TO` に同じ長さの書ける場所。
fn memory(bytes: &[u8]) -> BTreeMap<u32, u8> {
    let mut memory = BTreeMap::new();
    for ((&byte, from), to) in bytes.iter().zip(FROM..).zip(TO..) {
        memory.insert(from, byte);
        memory.insert(to, 0xEE);
    }
    memory
}

fn state(memory: &mut BTreeMap<u32, u8>) -> Copying<'_> {
    Copying { guest: Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))), pages: CodePage::Western }
}

fn taken(memory: &BTreeMap<u32, u8>, base: u32, len: usize) -> Vec<u8> {
    (base..).take(len).map(|at| memory.get(&at).copied().unwrap_or(0xEE)).collect()
}

fn value(answer: Result<Answer, Halt>) -> Result<u32, TestCaseError> {
    match answer {
        Ok(answer) => Ok(answer.value),
        Err(_) => Err(TestCaseError::fail("stopped")),
    }
}

type OnePlace = fn(Copying<'_>, (Va,)) -> Result<Answer, Halt>;
type Counted = fn(Copying<'_>, (Va, DataLength)) -> Result<Answer, Halt>;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_copies_keep_ascii_and_answer_their_shape(text in "[ -~]{0,40}") {
        let mut terminated = text.clone().into_bytes();
        terminated.push(0);
        let len = terminated.len();
        let count = DataLength(u32::try_from(len)?);
        let lower = terminated.to_ascii_lowercase();
        let upper = terminated.to_ascii_uppercase();
        let calls: [(OnePlace, &Vec<u8>); 2] = [(char_lower_a, &lower), (char_upper_a, &upper)];
        for (call, wanted) in calls {
            let mut memory = memory(&terminated);
            prop_assert_eq!(value(call(state(&mut memory), (Va::new(FROM),)))?, FROM);
            prop_assert_eq!(&taken(&memory, FROM, len), wanted);
        }
        let calls: [(Counted, &Vec<u8>); 2] = [(char_lower_buff_a, &lower), (char_upper_buff_a, &upper)];
        for (call, wanted) in calls {
            let mut memory = memory(&terminated);
            prop_assert_eq!(value(call(state(&mut memory), (Va::new(FROM), count)))?, count.0);
            prop_assert_eq!(&taken(&memory, FROM, len), wanted);
        }
        let wide: Vec<u8> = terminated.iter().flat_map(|&byte| [byte, 0]).collect();
        let widen = |bytes: &[u8]| bytes.iter().flat_map(|&byte| [byte, 0]).collect::<Vec<u8>>();
        let calls: [(OnePlace, Vec<u8>); 2] = [(char_lower_w, widen(&lower)), (char_upper_w, widen(&upper))];
        for (call, wanted) in calls {
            let mut memory = memory(&wide);
            prop_assert_eq!(value(call(state(&mut memory), (Va::new(FROM),)))?, FROM);
            prop_assert_eq!(taken(&memory, FROM, wide.len()), wanted);
        }
        let calls: [(Counted, Vec<u8>); 2] = [(char_lower_buff_w, widen(&lower)), (char_upper_buff_w, widen(&upper))];
        for (call, wanted) in calls {
            let mut memory = memory(&wide);
            prop_assert_eq!(value(call(state(&mut memory), (Va::new(FROM), count)))?, count.0);
            prop_assert_eq!(taken(&memory, FROM, wide.len()), wanted);
        }
        for call in [oem_to_char_a, char_to_oem_a] {
            let mut memory = memory(&terminated);
            prop_assert_eq!(value(call(state(&mut memory), (Va::new(FROM), Va::new(TO))))?, 1);
            prop_assert_eq!(&taken(&memory, TO, len), &terminated);
        }
        for call in [oem_to_char_buff_a, char_to_oem_buff_a] {
            let mut memory = memory(&terminated);
            prop_assert_eq!(value(call(state(&mut memory), (Va::new(FROM), Va::new(TO), count)))?, 1);
            prop_assert_eq!(&taken(&memory, TO, len), &terminated);
        }
    }
}
