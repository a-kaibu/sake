
use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_ordered::BTreeMap;
use sake_winapi::alloc::Release;
use sake_winapi::args::{InfoClass, ValueType};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{DnsRecordAt, WordOut};
use sake_winapi::step::{Answer, Halt, Operation as _, Step};

use crate::compare::{SetCompare, record_compare, set_detach};
use crate::copy::CopyRecords;
use crate::names::{compare_a, compare_w, validate_a, validate_utf8, validate_w};
use crate::records::{Extract, Free, MessageLength};
use crate::{Dns, DnsapiCase};

const FIRST: u32 = 0x1000;
const SECOND: u32 = 0x2000;
const NAME: u32 = 0x3000;
const OUT: u32 = 0x4000;

fn state(memory: &mut BTreeMap<u32, u8>) -> Dns<'_> {
    Dns { guest: Guest::sole(memory), code_page: CodePage::Western }
}

fn put(memory: &mut BTreeMap<u32, u8>, at: u32, bytes: &[u8]) {
    let mut next = at;
    for &byte in bytes {
        memory.insert(next, byte);
        next = next.wrapping_add(1);
    }
}

fn word_at(memory: &BTreeMap<u32, u8>, at: u32) -> u32 {
    let mut next = at;
    let bytes = core::array::from_fn(|_| {
        let byte = memory.get(&next).copied();
        next = next.wrapping_add(1);
        match byte {
            Some(byte) => byte,
            None => 0xaa,
        }
    });
    u32::from_le_bytes(bytes)
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

fn narrow(text: &str) -> Vec<u8> {
    text.bytes().chain([0]).collect()
}

/// UTF-8 の A レコード: 次、名前、型 1、長さ 4、旗、TTL、予約、アドレス。
fn record(memory: &mut BTreeMap<u32, u8>, at: u32, next: u32, address: u32) {
    let words = [next, NAME, 0x0004_0001, 0x0000_0002, 60, 0, address];
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    put(memory, at, &bytes);
    put(memory, NAME, &narrow("a.example"));
}

/// 32 ビットのレコードの番地。
fn at(address: u32) -> DnsRecordAt {
    DnsRecordAt::narrow(Va::new(address))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn names_compare_like_their_case(name in "[a-z]{1,8}\\.[a-z]{2,3}") {
        let mut memory = BTreeMap::new();
        put(&mut memory, FIRST, &narrow(&name));
        put(&mut memory, SECOND, &narrow(&name.to_ascii_uppercase()));
        put(&mut memory, NAME, &wide(&name));
        put(&mut memory, OUT, &wide(&name.to_ascii_uppercase()));
        prop_assert_eq!(compare_a(state(&mut memory), (Va::new(FIRST), Va::new(SECOND))), Ok(Answer::new(1)));
        prop_assert_eq!(compare_w(state(&mut memory), (Va::new(NAME), Va::new(OUT))), Ok(Answer::new(1)));
        prop_assert_eq!(compare_a(state(&mut memory), (Va::new(0), Va::new(SECOND))), Ok(Answer::new(0)));
    }

    #[test]
    fn every_form_validates_the_same_name(name in "[a-z]{1,8}(\\.[a-z]{2,3})?", format in 0u32..7) {
        let mut memory = BTreeMap::new();
        put(&mut memory, FIRST, &narrow(&name));
        put(&mut memory, NAME, &wide(&name));
        let wide_answer = validate_w(state(&mut memory), (Va::new(NAME), ValueType(format)));
        let utf8 = validate_utf8(state(&mut memory), (Va::new(FIRST), ValueType(format)));
        let ansi = validate_a(state(&mut memory), (Va::new(FIRST), ValueType(format)));
        prop_assert_eq!(&utf8, &ansi);
        prop_assert_eq!(utf8.map(|answer| answer.value), wide_answer.map(|answer| answer.value));
    }

    #[test]
    fn records_compare_and_split_by_their_fields(one in any::<u32>(), other in any::<u32>()) {
        let mut memory = BTreeMap::new();
        record(&mut memory, FIRST, SECOND, one);
        record(&mut memory, SECOND, 0, other);
        let same = record_compare(state(&mut memory), (at(FIRST), at(SECOND)));
        prop_assert_eq!(same, Ok(Answer::new(u32::from(one == other))));
        prop_assert_eq!(set_detach(state(&mut memory), (at(FIRST),)), Ok(Answer::new(0)));
    }

    #[test]
    fn a_set_differs_from_itself_in_nothing(address in any::<u32>()) {
        let mut memory = BTreeMap::new();
        record(&mut memory, FIRST, 0, address);
        record(&mut memory, SECOND, 0, address);
        put(&mut memory, OUT, &[0xaa; 4]);
        let step = SetCompare::start(state(&mut memory), (at(FIRST), at(SECOND), WordOut::narrow(Va::new(OUT)), WordOut::narrow(Va::new(0))));
        let Ok(Step::Ask(sizes, next)) = step else { return Err(TestCaseError::fail("block request")) };
        prop_assert!(sizes.0.is_empty());
        let done = SetCompare::resume(state(&mut memory), next, Some(Vec::new()));
        prop_assert_eq!(done.map(|step| matches!(step, Step::Done(answer) if answer.value == 1)), Ok(true));
        prop_assert_eq!(word_at(&memory, OUT), 0);
    }

    #[test]
    fn a_copy_keeps_the_address(address in any::<u32>()) {
        let mut memory = BTreeMap::new();
        record(&mut memory, FIRST, 0, address);
        put(&mut memory, SECOND, &[0; 0x100]);
        let step = CopyRecords::<true>::start(state(&mut memory), (at(FIRST), ValueType(2), ValueType(2)));
        let Ok(Step::Ask(sizes, next)) = step else { return Err(TestCaseError::fail("block request")) };
        prop_assert_eq!(sizes.0.len(), 1);
        let done = CopyRecords::<true>::resume(state(&mut memory), next, Some(vec![SECOND]));
        prop_assert_eq!(done.map(|step| matches!(step, Step::Done(answer) if answer.value == SECOND)), Ok(true));
        prop_assert_eq!(record_compare(state(&mut memory), (at(FIRST), at(SECOND))), Ok(Answer::new(1)));
        let mut again = BTreeMap::new();
        record(&mut again, FIRST, 0, address);
        let step = CopyRecords::<false>::start(state(&mut again), (at(FIRST), ValueType(2), ValueType(9)));
        prop_assert_eq!(step.map(|step| matches!(step, Step::Done(answer) if answer.value == 0)), Ok(true));
    }

    #[test]
    fn freeing_a_list_releases_each_record_once(count in 1u32..6) {
        let mut memory = BTreeMap::new();
        for index in 0..count {
            let at = FIRST.wrapping_add(index.wrapping_mul(0x40));
            let next = if index.wrapping_add(1) < count { at.wrapping_add(0x40) } else { 0 };
            record(&mut memory, at, next, index);
        }
        let mut released = Vec::new();
        let mut step = Free::<true>::start(state(&mut memory), (Va::new(FIRST), InfoClass(1)));
        while let Ok(Step::Ask(Release { block }, next)) = step {
            released.push(block);
            step = Free::<true>::resume(state(&mut memory), next, true);
        }
        prop_assert_eq!(sake_num::len32(released.len()), Some(count));
        let flat = Free::<false>::start(state(&mut memory), (Va::new(0), InfoClass(0)));
        prop_assert_eq!(flat.map(|step| matches!(step, Step::Done(_))), Ok(true));
        let Ok(Step::Ask(Release { block }, next)) = Free::<false>::start(state(&mut memory), (Va::new(FIRST), InfoClass(0))) else { return Err(TestCaseError::fail("release")) };
        prop_assert_eq!(block, FIRST);
        prop_assert_eq!(Free::<false>::resume(state(&mut memory), next, false), Err(Halt::Refused(DnsapiCase::UnknownBlock.into())));
    }

    #[test]
    fn a_short_message_is_refused_without_blocks(length in 0u16..12) {
        let mut memory = BTreeMap::new();
        put(&mut memory, FIRST, &vec![0; usize::from(length)]);
        let step = Extract::<true>::start(state(&mut memory), (Va::new(FIRST), MessageLength(length), WordOut::narrow(Va::new(OUT))));
        prop_assert_eq!(step.map(|step| matches!(step, Step::Done(_))), Ok(true));
    }
}
