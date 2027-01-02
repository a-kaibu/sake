//! 64 ビットの呼び出しの引数と答えを、32 ビットのスタックとレジスタに写す計算。

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_win64::call::{Arity, Entry, Form, REGISTERS, Returned, answer, entry_frame, integer_values, joined, Observing, copy_below, observed, slot_words, stacked};
    use sake_win64::types::{Count, Direction, Kind, Pointed, Value};

    proptest! {
        #[test]
        fn a_copy_fits_below_the_top(top in 0x1_0000_u64..0x7FFF_0000, length in 0_usize..512) {
            let at = copy_below(top, length).unwrap();
            prop_assert_eq!(at % 16, 0);
            prop_assert!(at.checked_add(u64::try_from(length).unwrap()).is_some_and(|end| end <= top));
        }

        #[test]
        fn an_observed_block_reverses_the_arguments_below_the_top(top in 0x1_0000_u64..0x7FFF_0000, args: [u64; 4]) {
            let (at, words) = observed(Observing { top, arguments: args }).unwrap();
            prop_assert_eq!(at % 16, 0);
            prop_assert!(at.checked_add(32).is_some_and(|end| end <= top && top.wrapping_sub(end) < 16));
            let [hwnd, message, wparam, lparam] = args;
            prop_assert_eq!(words, [lparam, wparam, message & 0xFFFF_FFFF, hwnd]);
        }

        #[test]
        fn the_frame_of_a_callback_is_aligned_and_keeps_the_spilled_arguments(rsp in 0x1_0000_u64..0x7FFF_0000, back: u64, args in prop::collection::vec(any::<u64>(), 0..12)) {
            let (entry, words) = entry_frame(Entry { rsp, back }, &args);
            prop_assert_eq!(entry % 16, 8);
            let end = u64::try_from(words.len()).unwrap().checked_mul(8).and_then(|len| entry.checked_add(len)).unwrap();
            prop_assert!(rsp.checked_sub(end).is_some_and(|spare| spare < 16));
            // 呼ばれた手続きは、五つ目からを戻り先と 32 バイトの置き場の上から読む。
            prop_assert_eq!(words.first(), Some(&back));
            prop_assert_eq!(&words[1 + REGISTERS..], args.get(REGISTERS..).unwrap_or_default());
        }
    }

    #[test]
    fn the_frame_of_a_callback_has_room_for_the_registers() {
        assert_eq!(entry_frame(Entry { rsp: 0x1000, back: 7 }, &[1]), (0xFD8, vec![7, 0, 0, 0, 0]));
        assert_eq!(entry_frame(Entry { rsp: 0xFF8, back: 7 }, &[1, 2, 3, 4, 5]), (0xFC8, vec![7, 0, 0, 0, 0, 5]));
    }

    fn pointed(direction: Direction, to: Kind, count: Count) -> Value {
        Value::Pointed(Pointed { direction, to, count })
    }

    proptest! {
        /// 幅の決まった整数の答えは EAX だけから、8 バイトの答えは EDX:EAX から作る。
        #[test]
        fn answers_keep_the_low_word(eax: u32, edx: u32) {
            let returned = Returned { eax, edx };
            prop_assert_eq!(answer(Some(Value::Word), returned), Some(u64::from(eax)));
            prop_assert_eq!(answer(Some(Value::Plain(Kind::Handle)), returned).map(|wide| wide & 0xFFFF_FFFF), Some(u64::from(eax)));
            prop_assert_eq!(answer(Some(Value::Plain(Kind::Same(8))), returned), Some(joined(returned)));
        }
    }

    #[test]
    fn answers_are_widened() {
        let (eax, edx) = (0x8000_0001, 0x9000_0002);
        let returned = Returned { eax, edx };
        assert_eq!(answer(Some(Value::Word), returned), Some(0x8000_0001));
        assert_eq!(answer(Some(Value::Plain(Kind::Same(4))), returned), Some(0x8000_0001));
        assert_eq!(answer(Some(Value::Plain(Kind::Same(8))), returned), Some(0x9000_0002_8000_0001));
        assert_eq!(answer(Some(Value::Plain(Kind::Handle)), returned), Some(0xFFFF_FFFF_8000_0001));
        assert_eq!(answer(Some(Value::Plain(Kind::Pointer)), returned), Some(0x8000_0001));
        assert_eq!(answer(Some(Value::Plain(Kind::Unsigned)), returned), Some(0x8000_0001));
        assert_eq!(answer(Some(Value::Plain(Kind::Unsigned)), Returned { eax: u32::MAX, edx }), Some(u64::MAX));
        for none in [None, Some(Value::Single), Some(Value::Double), Some(pointed(Direction::Both, Kind::Handle, Count::One))] {
            assert_eq!(answer(none, returned), None);
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(500))]

        /// 整数の引数は、初めの四つを同じ番のレジスタから、残りをスタックの順に取る。足りないスタックは断る。
        #[test]
        fn integer_arguments_come_from_registers_then_the_stack(count in 0usize..12, registers: [u64; REGISTERS], stack in prop::collection::vec(any::<u64>(), 8)) {
            let needed = stacked(count);
            prop_assert_eq!(needed, count.saturating_sub(REGISTERS));
            let values = integer_values(count, registers, &stack).unwrap();
            let expected: Vec<u64> = registers.iter().chain(&stack).copied().take(count).collect();
            prop_assert_eq!(values, expected);
            if needed > 0 {
                prop_assert_eq!(integer_values(count, registers, &stack[..needed.saturating_sub(1)]), None);
            }
        }

        /// 64 ビットの値は、32 ビットのスタックの語にして戻しても同じ。
        #[test]
        fn slots_survive_the_flat_stack(values in prop::collection::vec(any::<u64>(), 0..10), eax: u32, edx: u32) {
            let words = slot_words(&values);
            prop_assert_eq!(Some(words.len()), values.len().checked_mul(2));
            prop_assert_eq!(words.first().copied().map(u64::from), values.first().map(|value| value % (1 << 32)));
            let mut out = [0; 16];
            prop_assert_eq!(Form::Slots.slots(&words, &mut out), Some(values.as_slice()));
            prop_assert_eq!(Form::Slots.slots(&[eax], &mut out), None);
            let narrow = [eax, edx];
            let widened = [u64::from(eax), u64::from(edx)];
            prop_assert_eq!(Form::Stdcall.slots(&narrow, &mut out), Some(widened.as_slice()));
            prop_assert_eq!(Form::Stdcall.slots(&narrow, &mut out[..1]), None);
            let count = u8::try_from(values.len()).unwrap();
            prop_assert_eq!(usize::from(Form::Slots.words(Arity { stack: count.saturating_add(1), slots: count })), words.len());
            prop_assert_eq!(Form::Stdcall.words(Arity { stack: count, slots: count.saturating_add(1) }), count);
            prop_assert_eq!(joined(Returned { eax, edx }), u64::from(edx) << 32 | u64::from(eax));
        }
    }
}
