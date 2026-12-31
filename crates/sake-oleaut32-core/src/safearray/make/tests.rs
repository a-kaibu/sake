use proptest::prelude::*;
use sake_winapi::args::{DataLength, Number, Offset, ValueType};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;

use super::{
    E_OUTOFMEMORY, apart, block, release, safe_array_alloc_data, safe_array_alloc_descriptor, safe_array_alloc_descriptor_ex, safe_array_create, safe_array_create_ex,
    safe_array_create_vector, Heap,
};
use crate::fixture::Fake;
use sake_winapi::portable::{SafeArrayAt, WordOut};
use sake_winapi::word::Word;
use crate::layout::Bound;
use crate::safearray::{Array, Fail};

fn heap(machine: &mut Fake) -> Heap<'_> {
    Heap { machine, word: Word::Narrow }
}

/// VT_I4。
const INT: u32 = 3;
/// 範囲と出力の番地。
const ARGS: u32 = 0x100;

proptest! {
    /// ブロックは取れれば最後のエラーを 0 にし、二度は放せない。取れなければ NOT_ENOUGH_MEMORY。
    #[test]
    fn a_block_is_taken_and_released(size in 0_u32..64) {
        let mut fake = Fake::new();
        let start = block(&mut fake, size).unwrap().unwrap();
        prop_assert_eq!(fake.error, Some(WinError::SUCCESS));
        release(&mut fake, start).unwrap();
        prop_assert!(release(&mut fake, start).is_err());
        prop_assert_eq!(block(&mut fake, u32::MAX).unwrap(), None);
        prop_assert_eq!(fake.error, Some(WinError::NOT_ENOUGH_MEMORY));
    }

    /// 作った配列のデータは大きさだけの 0 で、範囲が入っている。要素にならない型と 0 次元は何も取らない。
    #[test]
    fn an_array_holds_zeros_of_its_size(count in 0_u32..32, low in any::<i32>()) {
        let mut fake = Fake::new();
        fake.guest().write(Va::new(ARGS), &Bound { count, low }.to_bytes()).unwrap();
        let made = safe_array_create(heap(&mut fake), (ValueType(INT), Number(1), Va::new(ARGS))).unwrap().value;
        let array = Array::read(&mut fake.guest(), (Va::new(made), Word::Narrow), 0).unwrap();
        prop_assert_eq!((array.dims, array.element), (1, 4));
        prop_assert_eq!(fake.read(Va::new(array.data), count.saturating_mul(4)), vec![0; sake_num::host_len(count.saturating_mul(4))]);
        prop_assert_eq!(fake.blocks.len(), 2);
        let none = safe_array_create(heap(&mut fake), (ValueType(INT), Number(0), Va::new(ARGS))).unwrap().value;
        let odd = safe_array_create_ex(heap(&mut fake), (ValueType(0), Number(1), Va::new(ARGS), Va::new(0))).unwrap().value;
        prop_assert_eq!((none, odd, fake.blocks.len()), (0, 0, 2));
        let huge = apart(&mut heap(&mut fake), 3, &[Bound { count: u32::MAX, low }]).unwrap_or(1);
        prop_assert_eq!((huge, fake.blocks.len()), (0, 2));
        let vector = safe_array_create_vector(heap(&mut fake), (ValueType(INT), Offset(low.cast_unsigned()), DataLength(count))).unwrap().value;
        prop_assert!(vector != 0 && vector != made);
        prop_assert_eq!(fake.blocks.len(), 3);
        prop_assert!(matches!(apart(&mut heap(&mut fake), 0, &[]), Err(Fail::Code(0))));
    }

    /// 記述は NULL の出力と 0 次元を断り、データは AllocData で持たせる。大きすぎれば E_OUTOFMEMORY。
    #[test]
    fn a_descriptor_is_given_data(count in 1_u32..32) {
        let mut fake = Fake::new();
        let out = Va::new(ARGS);
        let slot = WordOut::narrow(out);
        prop_assert_ne!(safe_array_alloc_descriptor(heap(&mut fake), (Number(0), slot)).unwrap().value, 0);
        prop_assert_ne!(safe_array_alloc_descriptor(heap(&mut fake), (Number(1), WordOut::narrow(Va::new(0)))).unwrap().value, 0);
        prop_assert_eq!(safe_array_alloc_descriptor_ex(heap(&mut fake), (ValueType(INT), Number(1), slot)).unwrap().value, 0);
        let made = u32::from_le_bytes(fake.guest().read::<4>(out).unwrap());
        let mut array = Array::read(&mut fake.guest(), (Va::new(made), Word::Narrow), 0).unwrap();
        fake.guest().write(array.bounds(), &Bound { count, low: 0 }.to_bytes()).unwrap();
        fake.guest().write(Va::new(made.wrapping_add(4)), &4_u32.to_le_bytes()).unwrap();
        prop_assert_eq!(safe_array_alloc_data(heap(&mut fake), (SafeArrayAt::narrow(Va::new(made)),)).unwrap().value, 0);
        array = Array::read(&mut fake.guest(), (Va::new(made), Word::Narrow), 0).unwrap();
        prop_assert!(array.data != 0);
        fake.guest().write(array.bounds(), &Bound { count: u32::MAX, low: 0 }.to_bytes()).unwrap();
        prop_assert_eq!(safe_array_alloc_data(heap(&mut fake), (SafeArrayAt::narrow(Va::new(made)),)).unwrap().value, E_OUTOFMEMORY);
    }
}
