//! 性能カウンターの性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{FromArg, Handle, Number, TextIn};
use sake_winapi::guest::{Guest, Ptr, Va};
use sake_winapi::portable::{CodeAt, HandleOut, LargeInteger};
use sake_winapi::step::{Answer, Operation, Step};

use super::instance::{CreateInstance, DeleteInstance, set_counter_ref_value, set_ulong_counter_value, set_ulong_long_counter_value};
use super::provider::{Providing, StopProvider, set_counter_set_info, start_provider, start_provider_ex};
use super::query::{Consuming, add_counters, close_query_handle, open_query_handle, query_counter_data};
use super::*;
use crate::testing::process;

const GUID: u32 = 0x1000;
const TEMPLATE: u32 = 0x1100;
const NAME: u32 = 0x1800;
const OUT: u32 = 0x1900;
const BLOCK: u32 = 0x2000;

fn memory() -> BTreeMap<u32, u8> {
    (GUID..0x3000).map(|at| (at, 0)).collect()
}

fn store(memory: &mut BTreeMap<u32, u8>, at: u32, bytes: &[u8]) {
    Guest::new(memory, process()).write(Va::new(at), bytes).unwrap();
}

fn word(memory: &BTreeMap<u32, u8>, at: u32) -> u32 {
    u32::from_le_bytes([0, 1, 2, 3].map(|offset| *memory.get(&at.wrapping_add(offset)).unwrap()))
}

fn providing<'a>(perf: &'a mut Perf, memory: &'a mut BTreeMap<u32, u8>) -> Providing<'a> {
    Providing { perf, guest: Guest::new(memory, process()) }
}

fn consuming<'a>(perf: &'a mut Perf, memory: &'a mut BTreeMap<u32, u8>) -> Consuming<'a> {
    Consuming { perf, count: 5, utc: 6, guest: Guest::new(memory, process()) }
}

fn out() -> HandleOut {
    HandleOut::narrow(Va::new(OUT))
}

fn provider(perf: &mut Perf, memory: &mut BTreeMap<u32, u8>) -> Handle {
    let started = start_provider(providing(perf, memory), (Va::new(GUID), CodeAt::narrow(Va::new(0)), out())).unwrap();
    assert_eq!(started, Answer::new(0));
    Handle(word(memory, OUT))
}

/// 型 `types` のカウンター (番号は 1 から) の組の雛形を置き、大きさを返す。
fn template(memory: &mut BTreeMap<u32, u8>, types: &[u32]) -> Number {
    let count = u32::try_from(types.len()).unwrap();
    store(memory, TEMPLATE + 32, &count.to_le_bytes());
    for (index, ty) in (0..count).zip(types) {
        let at = index.wrapping_mul(32).wrapping_add(TEMPLATE + 40);
        store(memory, at, &index.wrapping_add(1).to_le_bytes());
        store(memory, at.wrapping_add(4), &ty.to_le_bytes());
    }
    Number(count.wrapping_mul(32).wrapping_add(40))
}

fn registered(perf: &mut Perf, memory: &mut BTreeMap<u32, u8>, types: &[u32]) -> Handle {
    let handle = provider(perf, memory);
    let size = template(memory, types);
    assert_eq!(set_counter_set_info(providing(perf, memory), (handle, Va::new(TEMPLATE), size)).unwrap(), Answer::new(0));
    handle
}

fn create(perf: &mut Perf, memory: &mut BTreeMap<u32, u8>, handle: Handle) -> u32 {
    store(memory, NAME, &[b'a', 0, 0, 0]);
    let args = (handle, Va::new(TEMPLATE), TextIn::from_arg(NAME), Number(3));
    let Step::Ask(_, next) = CreateInstance::start(providing(perf, memory), args).unwrap() else { panic!("塊を頼まない") };
    let done = CreateInstance::resume(providing(perf, memory), next, Some(vec![BLOCK])).unwrap();
    assert!(matches!(done, Step::Done(answer) if answer == Answer::new(BLOCK)));
    BLOCK
}

#[test]
fn a_provider_takes_a_guid_and_an_out() {
    let (mut perf, mut memory) = (Perf::default(), memory());
    for (guid, at) in [(0, OUT), (GUID, 0)] {
        let args = (Va::new(guid), CodeAt::narrow(Va::new(0)), HandleOut::narrow(Va::new(at)));
        assert_eq!(start_provider(providing(&mut perf, &mut memory), args).unwrap(), Answer::new(87));
    }
    let first = provider(&mut perf, &mut memory);
    assert_ne!(first, provider(&mut perf, &mut memory));
}

#[test]
fn a_counter_set_is_registered_once() {
    let (mut perf, mut memory) = (Perf::default(), memory());
    let handle = provider(&mut perf, &mut memory);
    let size = template(&mut memory, &[0, 0x100]);
    let mut set = |memory: &mut BTreeMap<u32, u8>, size| set_counter_set_info(providing(&mut perf, memory), (handle, Va::new(TEMPLATE), size)).unwrap();
    assert_eq!(set(&mut memory, Number(size.0 - 1)), Answer::new(87));
    assert_eq!(set(&mut memory, size), Answer::new(0));
    assert_eq!(set(&mut memory, size), Answer::new(183));
}

#[test]
fn a_value_goes_only_into_its_own_form() {
    let (mut perf, mut memory) = (Perf::default(), memory());
    let handle = registered(&mut perf, &mut memory, &[0, 0x100]);
    let block = Va::new(create(&mut perf, &mut memory, handle));
    let long = |perf: &mut Perf, memory: &mut BTreeMap<u32, u8>, id| set_ulong_counter_value(providing(perf, memory), (handle, block, Number(id), Number(7))).unwrap();
    assert_eq!(long(&mut perf, &mut memory, 1), Answer::new(0));
    assert_eq!(long(&mut perf, &mut memory, 2), Answer::new(87));
    assert_eq!(long(&mut perf, &mut memory, 9), Answer::new(1168));
    let wide = set_ulong_long_counter_value(providing(&mut perf, &mut memory), (handle, block, Number(2), LargeInteger(0x1_0000_0002))).unwrap();
    assert_eq!(wide, Answer::new(0));
    let reference = set_counter_ref_value(providing(&mut perf, &mut memory), (handle, block, Number(1), Va::new(NAME))).unwrap();
    assert_eq!(reference, Answer::new(87));
    assert_eq!([word(&memory, BLOCK + 32), word(&memory, BLOCK + 40), word(&memory, BLOCK + 44)], [7, 2, 1]);
    let delete = DeleteInstance::start(providing(&mut perf, &mut memory), (handle, block)).unwrap();
    assert!(matches!(delete, Step::Ask(sake_winapi::alloc::Release(ref blocks), _) if blocks == &[BLOCK]));
    let stop = StopProvider::start(providing(&mut perf, &mut memory), (handle,)).unwrap();
    assert!(matches!(stop, Step::Ask(sake_winapi::alloc::Release(ref blocks), _) if blocks.is_empty()));
}

fn query(perf: &mut Perf, memory: &mut BTreeMap<u32, u8>) -> Handle {
    assert_eq!(open_query_handle(consuming(perf, memory), (TextIn::from_arg(0), out())).unwrap(), Answer::new(0));
    Handle(word(memory, OUT))
}

proptest! {
    #[test]
    fn a_short_context_is_refused(size in 0_u32..80) {
        let (mut perf, mut memory) = (Perf::default(), memory());
        store(&mut memory, NAME, &size.to_le_bytes());
        let answer = start_provider_ex(providing(&mut perf, &mut memory), (Va::new(GUID), Ptr::new(u64::from(NAME)), out())).unwrap();
        prop_assert_eq!(answer, Answer::new(if size < 24 { 87 } else { 0 }));
    }

    #[test]
    fn a_query_opens_and_closes(count in 1_usize..6) {
        let (mut perf, mut memory) = (Perf::default(), memory());
        let null = open_query_handle(consuming(&mut perf, &mut memory), (TextIn::from_arg(0), HandleOut::narrow(Va::new(0)))).unwrap();
        prop_assert_eq!(null, Answer::new(87));
        let queries: Vec<Handle> = (0..count).map(|_| query(&mut perf, &mut memory)).collect();
        for query in &queries {
            prop_assert_eq!(close_query_handle(consuming(&mut perf, &mut memory), (*query,)).unwrap(), Answer::new(0));
            prop_assert!(close_query_handle(consuming(&mut perf, &mut memory), (*query,)).is_err());
        }
        prop_assert_eq!(close_query_handle(consuming(&mut perf, &mut memory), (Handle(0),)).unwrap(), Answer::new(87));
    }

    #[test]
    fn every_identifier_is_marked_missing(count in 1_u32..5, spare in 0_u32..40) {
        let (mut perf, mut memory) = (Perf::default(), memory());
        let query = query(&mut perf, &mut memory);
        for index in 0..count {
            store(&mut memory, index.wrapping_mul(40).wrapping_add(TEMPLATE + 20), &40u32.to_le_bytes());
        }
        let added = add_counters(consuming(&mut perf, &mut memory), (query, Va::new(TEMPLATE), Number(count.wrapping_mul(40).wrapping_add(spare)))).unwrap();
        prop_assert_eq!(added, Answer::new(0));
        for index in 0..count {
            prop_assert_eq!(word(&memory, index.wrapping_mul(40).wrapping_add(TEMPLATE + 16)), 4200);
        }
        let short = add_counters(consuming(&mut perf, &mut memory), (query, Va::new(TEMPLATE), Number(spare))).unwrap();
        prop_assert_eq!(short, Answer::new(87));
    }

    #[test]
    fn the_data_is_only_a_header(size in 0_u32..100) {
        let (mut perf, mut memory) = (Perf::default(), memory());
        let query = query(&mut perf, &mut memory);
        let answer = query_counter_data(consuming(&mut perf, &mut memory), (query, Va::new(TEMPLATE), Number(size), Va::new(NAME))).unwrap();
        prop_assert_eq!(answer, Answer::new(if size < 48 { 8 } else { 0 }));
        prop_assert_eq!(word(&memory, NAME), 48);
        let header = [word(&memory, TEMPLATE), word(&memory, TEMPLATE + 8), word(&memory, TEMPLATE + 16)];
        prop_assert_eq!(header, if size < 48 { [0, 0, 0] } else { [48, 5, 6] });
    }
}

proptest! {
    #[test]
    fn a_counter_takes_one_form(ty in any::<u32>(), attributes in any::<u64>()) {
        let kind = kind_of(ty, attributes);
        let expected = match (attributes & 1, ty & 0x100) {
            (1, _) => Kind::Reference,
            (_, 0) => Kind::Long,
            _ => Kind::LongLong,
        };
        prop_assert_eq!(kind, expected);
    }

    #[test]
    fn an_instance_holds_its_slots_and_name(counters in 0_usize..100, units in 0_usize..300) {
        let size = u64::from(instance_size(Contents { counters, units }).unwrap());
        let used = u64::try_from(counters).unwrap().wrapping_mul(8).wrapping_add(u64::try_from(units).unwrap().wrapping_mul(2)).wrapping_add(34);
        prop_assert!(size % 8 == 0 && size >= used && size < used.wrapping_add(8));
    }
}
