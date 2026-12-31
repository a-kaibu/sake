use proptest::prelude::*;
use sake_winapi::args::Number;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{SafeArrayAt, WordOut};
use sake_winapi::word::Word;

use crate::layout::Bound;
use crate::safearray::{Array, bounds_at};

use super::{
    MOST_LOCKS, safe_array_access_data, safe_array_get_dim, safe_array_get_elemsize, safe_array_get_lbound, safe_array_get_ubound,
    safe_array_get_vartype, safe_array_lock, safe_array_ptr_of_index, safe_array_unlock,
};

/// 記述の番地。型は直前の語。
const ARRAY: u32 = 0x20;
/// データの番地。
const DATA: u32 = 0x80;
/// 添字の番地。
const INDICES: u32 = 0x40;
/// 出力先。
const OUT: u32 = 0x50;

/// 次元が一つ、要素 4 バイトの配列を置いたメモリ。
fn memory(locks: u32, count: u32, low: i32) -> sake_ordered::BTreeMap<u32, u8> {
    let mut memory: sake_ordered::BTreeMap<u32, u8> = (0..0x100).map(|at| (at, 0)).collect();
    let mut guest = Guest::sole(&mut memory);
    let words = [(ARRAY - 4, 3), (ARRAY, 0x0080_0001), (ARRAY + 4, 4), (ARRAY + 8, locks), (ARRAY + 12, DATA), (ARRAY + 16, count), (ARRAY + 20, low.cast_unsigned())];
    for (at, word) in words {
        guest.write(Va::new(at), &u32::to_le_bytes(word)).unwrap();
    }
    memory
}

/// `at` の語。
fn word(memory: &mut sake_ordered::BTreeMap<u32, u8>, at: u32) -> u32 {
    u32::from_le_bytes(Guest::sole(memory).read(Va::new(at)).unwrap())
}

proptest! {
    /// 次元・要素の大きさ・型・範囲の端は記述の通りに答える。
    #[test]
    fn a_vector_answers_its_shape(count in 0_u32..100, low in -100_i32..100) {
        let mut memory = memory(0, count, low);
        let array = SafeArrayAt::narrow(Va::new(ARRAY));
        let out = Va::new(OUT);
        prop_assert_eq!(safe_array_get_dim(Guest::sole(&mut memory), (array,)).unwrap().value, 1);
        prop_assert_eq!(safe_array_get_elemsize(Guest::sole(&mut memory), (array,)).unwrap().value, 4);
        prop_assert_eq!(safe_array_get_vartype(Guest::sole(&mut memory), (array, out)).unwrap().value, 0);
        prop_assert_eq!(word(&mut memory, OUT) & 0xFFFF, 3);
        prop_assert_eq!(safe_array_get_lbound(Guest::sole(&mut memory), (array, Number(1), out)).unwrap().value, 0);
        prop_assert_eq!(word(&mut memory, OUT).cast_signed(), low);
        prop_assert_eq!(safe_array_get_ubound(Guest::sole(&mut memory), (array, Number(1), out)).unwrap().value, 0);
        prop_assert_eq!(word(&mut memory, OUT).cast_signed(), low.checked_add(i32::try_from(count).unwrap()).and_then(|end| end.checked_sub(1)).unwrap());
        prop_assert_eq!(safe_array_get_ubound(Guest::sole(&mut memory), (array, Number(2), out)).unwrap().value, 0x8002_000B);
    }

    /// 任意の順の錠の操作で、錠の数は上限と 0 の間を保つ。
    #[test]
    fn locks_stay_between_the_limits(start in prop_oneof![0_u32..3, MOST_LOCKS - 2..=MOST_LOCKS], turns in prop::collection::vec(0_u8..3, 0..10)) {
        let mut memory = memory(start, 3, 0);
        let mut model = start;
        for turn in turns {
            let array = SafeArrayAt::narrow(Va::new(ARRAY));
            let answer = match turn {
                0 => safe_array_lock(Guest::sole(&mut memory), (array,)),
                1 => safe_array_access_data(Guest::sole(&mut memory), (array, WordOut::narrow(Va::new(OUT)))),
                _ => safe_array_unlock(Guest::sole(&mut memory), (array,)),
            };
            let expected = if turn == 2 { model.checked_sub(1) } else { model.checked_add(1).filter(|_| model < MOST_LOCKS) };
            prop_assert_eq!(answer.unwrap().value, if expected.is_some() { 0 } else { 0x8000_FFFF });
            model = expected.unwrap_or(model);
            prop_assert_eq!(word(&mut memory, ARRAY + 8), model);
        }
    }

    /// 要素の番地は範囲の中の添字だけに答える。
    #[test]
    fn an_index_inside_the_bounds_has_an_address(count in 0_u32..10, low in -5_i32..5, index in -20_i32..20) {
        let mut memory = memory(0, count, low);
        Guest::sole(&mut memory).write(Va::new(INDICES), &index.to_le_bytes()).unwrap();
        let answer = safe_array_ptr_of_index(Guest::sole(&mut memory), (SafeArrayAt::narrow(Va::new(ARRAY)), Va::new(INDICES), WordOut::narrow(Va::new(OUT)))).unwrap();
        let inside = index >= low && i64::from(index) < i64::from(low).saturating_add(i64::from(count));
        prop_assert_eq!(answer.value, if inside { 0 } else { 0x8002_000B });
        if inside {
            prop_assert_eq!(word(&mut memory, OUT), u32::try_from(index.saturating_sub(low)).unwrap().saturating_mul(4).saturating_add(DATA));
        }
    }

    /// 記述を読み直した欄と、範囲と、要素の番地は、置いた通り。
    #[test]
    fn a_descriptor_reads_back(count in 1_u32..10, low in -5_i32..5, at in 0_u32..10) {
        let mut memory = memory(0, count, low);
        let at = at.min(count.saturating_sub(1));
        let index = low.saturating_add(i32::try_from(at).unwrap());
        Guest::sole(&mut memory).write(Va::new(INDICES), &index.to_le_bytes()).unwrap();
        let array = Array::read(&mut Guest::sole(&mut memory), (Va::new(ARRAY), Word::Narrow), 0).unwrap();
        prop_assert!(array.has(0x80) && !array.has(0x20));
        prop_assert_eq!(bounds_at(&mut Guest::sole(&mut memory), array.bounds(), array.dims).unwrap(), vec![Bound { count, low }]);
        let element = array.element_at(&mut Guest::sole(&mut memory), INDICES).unwrap();
        prop_assert_eq!(element.get(), DATA.saturating_add(at.saturating_mul(4)));
    }
}
