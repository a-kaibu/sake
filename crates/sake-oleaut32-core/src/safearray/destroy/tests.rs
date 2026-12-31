use proptest::prelude::*;
use sake_variant::locale::Locale;
use sake_winapi::args::{DataLength, Offset, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::portable::{SafeArrayAt, WordOut};
use sake_winapi::step::Operation;
use sake_winapi::word::Word;

use super::{SafeArrayDestroy, safe_array_destroy_descriptor};
use crate::errand::Calling;
use crate::fixture::Fake;
use crate::safearray::copy::SafeArrayCopy;
use crate::safearray::make::{Heap, safe_array_alloc_descriptor, safe_array_create_vector};
use crate::safearray::redim::SafeArrayRedim;
use crate::safearray::{Array, E_INVALIDARG};

/// 出力の置き場所。
const OUT: Va = Va::new(0x100);
/// 範囲の置き場所。
const BOUND: Va = Va::new(0x200);
/// VT_I4。
const LONG: u32 = 3;

fn calling(machine: &mut Fake) -> Calling<'_> {
    Calling { machine, default: Locale::English, word: Word::Narrow }
}

fn heap(machine: &mut Fake) -> Heap<'_> {
    Heap { machine, word: Word::Narrow }
}

fn at(array: u32) -> SafeArrayAt {
    SafeArrayAt::narrow(Va::new(array))
}

fn out() -> WordOut {
    WordOut::narrow(OUT)
}

fn vector(machine: &mut Fake, count: u32) -> u32 {
    safe_array_create_vector(heap(machine), (ValueType(LONG), Offset(0), DataLength(count))).unwrap().value
}

fn data(machine: &mut Fake, array: u32) -> u32 {
    Array::read(&mut machine.guest(), (Va::new(array), Word::Narrow), E_INVALIDARG).unwrap().data
}

proptest! {
    #[test]
    fn a_descriptor_is_freed_unless_locked(dims in 1_u32..4) {
        let mut machine = Fake::new();
        safe_array_alloc_descriptor(heap(&mut machine), (sake_winapi::args::Number(dims), out())).unwrap();
        let array = u32::from_le_bytes(machine.guest().read::<4>(OUT).unwrap());
        safe_array_destroy_descriptor(heap(&mut machine), (at(array),)).unwrap();
        prop_assert!(machine.blocks.is_empty());
    }

    #[test]
    fn a_copy_holds_the_same_numbers_and_destroying_frees_everything(numbers in prop::collection::vec(any::<u32>(), 1..8), kept in 1_u32..12) {
        let mut machine = Fake::new();
        let count = sake_num::len32(numbers.len()).unwrap();
        let array = vector(&mut machine, count);
        let bytes: Vec<u8> = numbers.iter().flat_map(|number| number.to_le_bytes()).collect();
        let source = data(&mut machine, array);
        machine.guest().write(Va::new(source), &bytes).unwrap();
        SafeArrayCopy::start(calling(&mut machine), (at(array), out())).unwrap();
        let copy = u32::from_le_bytes(machine.guest().read::<4>(OUT).unwrap());
        let copied = data(&mut machine, copy);
        prop_assert_eq!(machine.read(Va::new(copied), count.wrapping_mul(4)), bytes.clone());
        let bound: Vec<u8> = [kept, 0].iter().flat_map(|word| word.to_le_bytes()).collect();
        machine.guest().write(BOUND, &bound).unwrap();
        SafeArrayRedim::start(calling(&mut machine), (at(copy), BOUND)).unwrap();
        let resized = data(&mut machine, copy);
        let same = count.min(kept).wrapping_mul(4);
        prop_assert_eq!(machine.read(Va::new(resized), same), bytes[..sake_num::host_len(same)].to_vec());
        SafeArrayDestroy::start(calling(&mut machine), (at(array),)).unwrap();
        SafeArrayDestroy::start(calling(&mut machine), (at(copy),)).unwrap();
        prop_assert!(machine.blocks.is_empty());
    }
}
