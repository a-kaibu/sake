//! 登録の関数の性質。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_core::end::Case;
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{ClassNames, Registry, register_a, register_format_w, register_message_w};
use crate::atoms::{Atoms, FIRST_ATOM};
use crate::cases::User32Case;

/// 大文字の形のクラスの名前。
struct Classes(Vec<&'static [u8]>);

impl ClassNames for Classes {
    fn class_named(&self, key: &[u8]) -> bool {
        self.0.contains(&key)
    }
}

const NARROW: u32 = 0x0001_0000;
const WIDE: u32 = 0x0002_0000;

struct World {
    memory: BTreeMap<u32, u8>,
    atoms: Atoms,
    classes: Classes,
}

impl World {
    /// `NARROW` にバイトの名前、`WIDE` に UTF-16 の名前を置く。
    fn new(narrow: &str, wide: &str) -> Self {
        let mut memory = BTreeMap::new();
        for (&byte, at) in narrow.as_bytes().iter().chain([&0]).zip(NARROW..) {
            memory.insert(at, byte);
        }
        for (byte, at) in wide.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).zip(WIDE..) {
            memory.insert(at, byte);
        }
        Self { memory, atoms: Atoms::default(), classes: Classes(vec![b"OWNCLASS"]) }
    }

    fn state(&mut self) -> Registry<'_> {
        let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        let guest = Guest::new(&mut self.memory, process);
        Registry { guest, atoms: &mut self.atoms, classes: &self.classes }
    }
}

fn value(answer: Result<Answer, Halt>) -> Option<u32> {
    answer.ok().map(|answer| answer.value)
}

fn case(answer: Result<Answer, Halt>) -> Option<Case> {
    match answer {
        Err(Halt::Refused(case)) => Some(case),
        _ => None,
    }
}

proptest! {
    /// 大文字と小文字だけが違う名前は、どの関数でも同じ番号になり、番号は表の初めから取る。
    #[test]
    fn a_name_has_one_number_across_the_functions(name in "[a-z]{1,32}") {
        let mut world = World::new(&name, &name.to_ascii_uppercase());
        let first = Some(u32::from(FIRST_ATOM));
        prop_assert_eq!(value(register_a(world.state(), (Va::new(NARROW),))), first);
        prop_assert_eq!(value(register_message_w(world.state(), (Va::new(WIDE),))), first);
        prop_assert_eq!(value(register_format_w(world.state(), (Va::new(WIDE),))), first);
    }

    /// 255 単位までの名前は登録でき、長い名前は扱わない。
    #[test]
    fn only_names_up_to_255_units_are_taken(len in 250usize..262) {
        let name = "x".repeat(len);
        let mut world = World::new(&name, &name);
        let fits = len <= 255;
        prop_assert_eq!(value(register_a(world.state(), (Va::new(NARROW),))).is_some(), fits);
        prop_assert_eq!(value(register_message_w(world.state(), (Va::new(WIDE),))).is_some(), fits);
        prop_assert_eq!(value(register_format_w(world.state(), (Va::new(WIDE),))).is_some(), fits);
    }
}

#[test]
fn empty_names_answer_zero_and_take_no_number() {
    let mut world = World::new("", "");
    assert_eq!(value(register_a(world.state(), (Va::new(NARROW),))), Some(0));
    assert_eq!(value(register_message_w(world.state(), (Va::new(WIDE),))), Some(0));
    assert_eq!(world.atoms, Atoms::default());
}

#[test]
fn numbers_classes_and_wide_letters_are_refused() {
    let mut world = World::new("OwnClass", "é");
    let number = Va::new(0x1234);
    assert_eq!(case(register_a(world.state(), (number,))), Some(Case::from(User32Case::IntAtomName)));
    assert_eq!(case(register_format_w(world.state(), (number,))), Some(Case::from(User32Case::IntAtomName)));
    assert_eq!(case(register_a(world.state(), (Va::new(NARROW),))), Some(Case::from(User32Case::ClassNameSameAsWindow)));
    assert_eq!(case(register_message_w(world.state(), (Va::new(WIDE),))), Some(Case::from(User32Case::NonAsciiClassName)));
    assert_eq!(case(register_format_w(world.state(), (Va::new(WIDE),))), Some(Case::from(User32Case::NameOver255BytesOrNonAscii)));
    assert_eq!(world.atoms, Atoms::default());
}

#[test]
fn an_unreadable_name_faults() {
    let mut world = World::new("a", "a");
    let far = Va::new(0x0009_0000);
    assert!(matches!(register_a(world.state(), (far,)), Err(Halt::Fault(_))));
    assert!(matches!(register_message_w(world.state(), (far,)), Err(Halt::Fault(_))));
}
