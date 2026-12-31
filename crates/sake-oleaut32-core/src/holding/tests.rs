use proptest::prelude::*;
use sake_variant::locale::Locale;
use sake_winapi::guest::Va;
use sake_winapi::invoke::Returned;
use sake_winapi::portable::{Portable, VariantAt};
use sake_winapi::step::{Operation, Step};
use sake_winapi::word::Word;

use super::{VariantClear, VariantCopy, variant_init};
use crate::bstr::shared::made;
use crate::errand::Calling;
use crate::fixture::Fake;

/// VARIANT の置き場所。
const AT: u32 = 0x100;
/// 写し先。
const TO: u32 = 0x200;
/// オブジェクト。
const OBJECT: u32 = 0x400;
/// 関数の表。
const TABLE: u32 = 0x500;
/// VT_BSTR。
const TEXT: u32 = 8;
/// VT_UNKNOWN。
const UNKNOWN: u32 = 0xD;

fn calling(machine: &mut Fake) -> Calling<'_> {
    Calling { machine, default: Locale::English, word: Word::Narrow }
}

fn put(machine: &mut Fake, at: u32, words: &[u32]) {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    machine.guest().write(Va::new(at), &bytes).unwrap();
}

fn variant(at: u32) -> VariantAt {
    VariantAt::from_slot(u64::from(at), Word::Narrow).unwrap()
}

proptest! {
    #[test]
    fn an_initialized_variant_is_zero(words: [u32; 4]) {
        let mut machine = Fake::new();
        put(&mut machine, AT, &words);
        variant_init(calling(&mut machine), (variant(AT),)).unwrap();
        prop_assert_eq!(machine.read(Va::new(AT), 16), vec![0; 16]);
        put(&mut machine, AT, &[u32::MAX; 6]);
        let wide = VariantAt::from_slot(u64::from(AT), Word::Wide).unwrap();
        variant_init(calling(&mut machine), (wide,)).unwrap();
        prop_assert_eq!(machine.read(Va::new(AT), 24), vec![0; 24]);
    }

    #[test]
    fn copying_a_string_makes_a_second_block_and_clearing_frees_both(bytes in prop::collection::vec(any::<u8>(), 0..32)) {
        let mut machine = Fake::new();
        let string = made(&mut machine, &bytes).unwrap();
        put(&mut machine, AT, &[TEXT, 0, string, 0]);
        put(&mut machine, TO, &[0; 4]);
        VariantCopy::start(calling(&mut machine), (variant(TO), variant(AT))).unwrap();
        prop_assert_eq!(machine.blocks.len(), 2);
        VariantClear::start(calling(&mut machine), (variant(TO),)).unwrap();
        VariantClear::start(calling(&mut machine), (variant(AT),)).unwrap();
        prop_assert!(machine.blocks.is_empty());
    }

    #[test]
    fn clearing_an_object_releases_it_once(release in 1_u32..0x7FFF_FFFF, count: u32) {
        let mut machine = Fake::new();
        put(&mut machine, OBJECT, &[TABLE]);
        put(&mut machine, TABLE, &[0, 0, release]);
        put(&mut machine, AT, &[UNKNOWN, 0, OBJECT, 0]);
        let step = VariantClear::start(calling(&mut machine), (variant(AT),)).unwrap();
        let Step::Ask(invoke, next) = step else { return Err(TestCaseError::fail("Release を呼ばない")) };
        prop_assert_eq!(invoke.target, release);
        let done = VariantClear::resume(calling(&mut machine), next, Returned { value: count, blocks: Vec::new() }).unwrap();
        let finished = matches!(done, Step::Done(answer) if answer.value == 0);
        prop_assert!(finished);
        prop_assert_eq!(machine.read(Va::new(AT), 2), vec![0; 2]);
    }
}
