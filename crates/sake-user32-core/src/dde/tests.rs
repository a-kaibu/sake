//! DDEML の処理の性質。

use sake_winapi::encoding::Encoding;
use core::num::NonZeroU32;

use kome::{InstanceId, ThreadId};
use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Flags, Handle, Number};
use sake_winapi::guest::{Guest, Ptr, Va};

use super::Dde;
use super::calls::{MetricsPreparation, Strings, View, compare, connect, create, free, initialize, keep, last_error, name_service, query, uninitialize};

/// 実体の番号の番地と、文字列の番地。
const ID: u32 = 0x1000;
const TEXT: u32 = 0x2000;
const OUT: u32 = 0x3000;

/// 準備を済ませた回数。
#[derive(Default)]
struct Prepared(u32);

impl MetricsPreparation for Prepared {
    fn first_instance(&mut self) {
        self.0 = self.0.saturating_add(1);
    }
}

fn thread() -> ThreadId {
    ThreadId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
}

fn view<'a>(dde: &'a mut Dde, memory: &'a mut BTreeMap<u32, u8>, metrics: &'a mut Prepared) -> View<'a> {
    View { dde, thread: thread(), guest: Guest::sole(memory), page: CodePage::Western, metrics }
}

fn memory(text: &str) -> BTreeMap<u32, u8> {
    let mut memory = BTreeMap::new();
    for at in 0..4 {
        memory.insert(ID.wrapping_add(at), 0);
    }
    for (at, byte) in (0u32..).zip(text.bytes().chain([0])) {
        memory.insert(TEXT.wrapping_add(at), byte);
    }
    for at in 0..600 {
        memory.insert(OUT.wrapping_add(at), b'#');
    }
    memory
}

fn start(dde: &mut Dde, memory: &mut BTreeMap<u32, u8>) -> u32 {
    let mut prepared = Prepared::default();
    let made = initialize(view(dde, memory, &mut prepared), (Va::new(ID), Ptr::new(1), Flags(0), Number(0))).expect("書ける番地");
    assert_eq!((made.value, prepared.0), (0, 1));
    u32::from_le_bytes(core::array::from_fn(|at| *memory.get(&ID.wrapping_add(u32::try_from(at).expect("4 未満"))).expect("書いた番地")))
}

proptest! {
    #[test]
    fn a_string_keeps_its_handle_until_its_references_are_freed(text in "[a-zA-Z0-9]{1,40}", keeps in 0_usize..4) {
        let strings = Strings { encoding: Encoding::Ansi, page: CodePage::Western };
        let mut dde = Dde::default();
        let mut memory = memory(&text);
        let id = start(&mut dde, &mut memory);
        let handle = create(view(&mut dde, &mut memory, &mut Prepared::default()), strings, (Number(id), Va::new(TEXT), Flags(0))).expect("読める番地").value;
        prop_assert!(handle >= 0xC000);
        for _ in 0..keeps {
            prop_assert_eq!(keep(view(&mut dde, &mut memory, &mut Prepared::default()), (Number(id), Handle(handle))).expect("生きた実体").value, 1);
        }
        let asked = |dde: &mut Dde, memory: &mut BTreeMap<u32, u8>| query(view(dde, memory, &mut Prepared::default()), strings, (Number(id), Handle(handle), Va::new(0), Number(0), Flags(0))).expect("大きさを問う").value;
        for _ in 0..keeps {
            prop_assert_eq!(free(view(&mut dde, &mut memory, &mut Prepared::default()), (Number(id), Handle(handle))).expect("生きた実体").value, 1);
            let length = asked(&mut dde, &mut memory);
            prop_assert_eq!(usize::try_from(length).expect("短い"), text.len());
        }
        free(view(&mut dde, &mut memory, &mut Prepared::default()), (Number(id), Handle(handle))).expect("生きた実体");
        let gone = asked(&mut dde, &mut memory);
        prop_assert_eq!(gone, 0);
    }

    #[test]
    fn a_query_copies_a_prefix_and_a_terminator(text in "[a-z]{1,30}", room in 2_u32..40) {
        let strings = Strings { encoding: Encoding::Ansi, page: CodePage::Western };
        let mut dde = Dde::default();
        let mut memory = memory(&text);
        let id = start(&mut dde, &mut memory);
        let handle = create(view(&mut dde, &mut memory, &mut Prepared::default()), strings, (Number(id), Va::new(TEXT), Flags(0))).expect("読める番地").value;
        let copied = query(view(&mut dde, &mut memory, &mut Prepared::default()), strings, (Number(id), Handle(handle), Va::new(OUT), Number(room), Flags(0))).expect("書ける番地").value;
        let copied = usize::try_from(copied).expect("短い");
        prop_assert_eq!(copied, text.len().min(usize::try_from(room).expect("短い").saturating_sub(1)));
        let written: Vec<u8> = (0..=copied).map(|at| *memory.get(&OUT.wrapping_add(u32::try_from(at).expect("短い"))).expect("書いた番地")).collect();
        prop_assert_eq!(&written[..copied], &text.as_bytes()[..copied]);
        prop_assert_eq!(written[copied], 0);
    }

    #[test]
    fn an_error_is_read_once(service in any::<u32>()) {
        let mut dde = Dde::default();
        let mut memory = memory("a");
        let id = start(&mut dde, &mut memory);
        connect(view(&mut dde, &mut memory, &mut Prepared::default()), (Number(id), Handle(service), Handle(service), Va::new(0))).expect("相手はいない");
        let first = last_error(view(&mut dde, &mut memory, &mut Prepared::default()), (Number(id),)).expect("生きた実体").value;
        prop_assert_eq!(first, super::NO_CONVERSATION);
        let second = last_error(view(&mut dde, &mut memory, &mut Prepared::default()), (Number(id),)).expect("生きた実体").value;
        prop_assert_eq!(second, 0);
    }

    #[test]
    fn an_ended_instance_is_refused_everything(command in any::<u32>()) {
        let mut dde = Dde::default();
        let mut memory = memory("a");
        let id = start(&mut dde, &mut memory);
        prop_assert_eq!(uninitialize(view(&mut dde, &mut memory, &mut Prepared::default()), (Number(id),)).expect("生きた実体").value, 1);
        prop_assert_eq!(uninitialize(view(&mut dde, &mut memory, &mut Prepared::default()), (Number(id),)).expect("終わった実体").value, 0);
        prop_assert_eq!(name_service(view(&mut dde, &mut memory, &mut Prepared::default()), (Number(id), Handle(0xC000), Handle(0), Flags(command))).expect("終わった実体").value, 0);
    }

    #[test]
    fn handles_compare_by_number(one in any::<u32>(), other in any::<u32>()) {
        let mut dde = Dde::default();
        let mut memory = memory("a");
        let forward = compare(view(&mut dde, &mut memory, &mut Prepared::default()), (Handle(one), Handle(other))).expect("比べられる").value.cast_signed();
        let backward = compare(view(&mut dde, &mut memory, &mut Prepared::default()), (Handle(other), Handle(one))).expect("比べられる").value.cast_signed();
        prop_assert_eq!(forward, backward.wrapping_neg());
        let same = forward == 0;
        prop_assert_eq!(same, one == other);
    }

    #[test]
    fn only_the_three_code_pages_are_read(code in any::<u32>(), encoding in prop_oneof![Just(Encoding::Ansi), Just(Encoding::Wide)]) {
        let strings = Strings { encoding, page: CodePage::Western };
        let encoding = strings.encoding_of(code);
        prop_assert_eq!(encoding.is_some(), matches!(code, 0 | 1004 | 1200));
    }
}
