//! 64 ビットの呼び出しを、32 ビットの stdcall の呼び出しにする計算。

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_win64::call::{Arg, Arity, Copy, Entry, Form, REGISTERS, Returned, Written, answer, entry_frame, gather, integer_values, joined, lower, slot_words, spilled, stacked};
    use sake_win64::types::{Count, Direction, Function, Kind, Lost, Pointed, Value, function, structure};

    fn takes(params: Vec<Value>) -> Function {
        Function { answer: None, params }
    }

    proptest! {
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

    proptest! {
        /// 構造体を書くかは答えの 32 ビットだけで決まり、0 でないときと 0 のときはちょうど裏返し、-1 でないときは -1 を裏返して 0 と比べたのと同じ。
        #[test]
        fn structures_are_written_when_the_answer_says_so(eax in prop_oneof![Just(0_u32), Just(u32::MAX), any::<u32>()]) {
            prop_assert_eq!([Written::Nothing, Written::Always, Written::NonZero].map(|written| written.applies(eax)), [false, true, eax != 0]);
            prop_assert_ne!(Written::Zero.applies(eax), Written::NonZero.applies(eax));
            prop_assert_eq!(Written::NotMinusOne.applies(eax), Written::NonZero.applies(!eax));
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

    #[test]
    fn values_are_pushed_by_size() {
        let garbage = 0xDEAD_BEEF_0000_0000_u64;
        let sizes = |params: &[Value], values: &[u64]| lower(&takes(params.to_vec()), values);
        let same = |len| Value::Plain(Kind::Same(len));
        assert_eq!(
            sizes(&[Value::Word, Value::Single, Value::Double, same(1), same(2), same(4), same(8), same(16)], &[garbage | 1, garbage | 2, garbage | 3, garbage | 4, garbage | 5, garbage | 6, garbage | 7, 0x1000]),
            Ok(vec![Arg::Word(1), Arg::Word(2), Arg::Long(garbage | 3), Arg::Word(4), Arg::Word(5), Arg::Word(6), Arg::Long(garbage | 7), Arg::Inline { at: 0x1000, len: 16 }])
        );
        // 3 バイトの構造体も番地で渡る。
        assert_eq!(sizes(&[same(3)], &[0x2000]), Ok(vec![Arg::Inline { at: 0x2000, len: 3 }]));
        assert_eq!(sizes(&[Value::Plain(Kind::Handle), Value::Plain(Kind::Signed)], &[garbage | 8, u64::MAX]), Ok(vec![Arg::Word(8), Arg::Word(u32::MAX)]));
    }

    #[test]
    fn copies_follow_the_count() {
        let wait = function("kernel32", "WaitForMultipleObjects").unwrap();
        let copy = Copy { at: 0x5000, kind: Kind::Handle, count: 3, direction: Direction::Read };
        assert_eq!(lower(&wait, &[3, 0x5000, 0, 9]), Ok(vec![Arg::Word(3), Arg::Copy(copy), Arg::Word(0), Arg::Word(9)]));
        assert_eq!(copy.lengths(), Ok((12, 24)));
        // 並びの無い呼び出しは写しを作らない。
        assert_eq!(lower(&wait, &[3, 0, 0, 9]), Ok(vec![Arg::Word(3), Arg::Word(0), Arg::Word(0), Arg::Word(9)]));

        // 長さをバイトで持つ引数は、32 ビットの形の長さになる。
        let shape = structure("STARTUPINFOW").unwrap();
        let by_bytes = takes(vec![pointed(Direction::Write, Kind::Struct("STARTUPINFOW"), Count::Bytes(1)), Value::Word]);
        let wide = u64::try_from(shape.wide * 2).unwrap();
        let narrow = u32::try_from(shape.narrow * 2).unwrap();
        assert_eq!(lower(&by_bytes, &[0x6000, wide]), Ok(vec![Arg::Copy(Copy { at: 0x6000, kind: Kind::Struct("STARTUPINFOW"), count: 2, direction: Direction::Write }), Arg::Word(narrow)]));
        assert_eq!(lower(&by_bytes, &[0x6000, wide - 1]), Err(Lost::Length));

        let one = takes(vec![pointed(Direction::Both, Kind::Struct("STARTUPINFOW"), Count::One)]);
        assert_eq!(lower(&one, &[0x7000]), Ok(vec![Arg::Copy(Copy { at: 0x7000, kind: Kind::Struct("STARTUPINFOW"), count: 1, direction: Direction::Both })]));
    }

    #[test]
    fn what_cannot_be_lowered_is_named() {
        let high = 0x1_0000_0000_u64;
        let one = |value, given| lower(&takes(vec![value]), &[given]);
        for kind in [Kind::Pointer, Kind::Opaque, Kind::Unsigned, Kind::Signed] {
            assert_eq!(one(Value::Plain(kind), high), Err(Lost::Large(high)), "{kind:?}");
        }
        assert_eq!(one(Value::Plain(Kind::Same(16)), high), Err(Lost::Large(high)));
        assert_eq!(one(Value::Plain(Kind::Function), 0x1000), Err(Lost::Function));
        assert_eq!(one(pointed(Direction::Read, Kind::Struct("STARTUPINFOW"), Count::One), high), Err(Lost::Large(high)));
        assert_eq!(one(pointed(Direction::Read, Kind::Struct("NO_SUCH_STRUCT"), Count::One), 0x1000), Err(Lost::Length));
        assert_eq!(lower(&takes(vec![Value::Word]), &[]), Err(Lost::Length));
        assert_eq!(lower(&takes(vec![]), &[1]), Err(Lost::Length));

        // 32 ビットのスタックに置ける長さまで (64 ビットの形で 64 KiB)。
        let wait = function("kernel32", "WaitForMultipleObjects").unwrap();
        assert!(lower(&wait, &[0x2000, 0x5000, 0, 9]).is_ok());
        assert_eq!(lower(&wait, &[0x2001, 0x5000, 0, 9]), Err(Lost::Length));

        let copy = |kind, direction| Copy { at: 0, kind, count: 1, direction };
        let info = copy(Kind::Struct("STARTUPINFOW"), Direction::Both);
        let (narrow, wide) = info.lengths().unwrap();
        assert_eq!(info.narrowed(&vec![0xFF; wide]), Err(Lost::Large(u64::MAX)));
        assert_eq!(info.narrowed(&vec![0; wide - 1]), Err(Lost::Length));
        assert_eq!(info.widened(&vec![0; narrow], &mut vec![0; wide - 1]), Err(Lost::Length));
        assert_eq!(info.widened(&vec![0; narrow - 1], &mut vec![0; wide]), Err(Lost::Length));
        assert_eq!(copy(Kind::Function, Direction::Write).widened(&[1, 0, 0, 0], &mut [0; 8]), Err(Lost::Function));
        assert_eq!(copy(Kind::Struct("NO_SUCH_STRUCT"), Direction::Read).narrowed(&[]), Err(Lost::Length));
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

    /// 引数の形の一つずつ。
    fn shapes() -> impl Strategy<Value = Value> {
        prop_oneof![Just(Value::Word), Just(Value::Single), Just(Value::Double), Just(Value::Plain(Kind::Handle)), Just(pointed(Direction::Both, Kind::Handle, Count::One))]
    }

    #[test]
    fn outputs_are_copied_back_only_when_written() {
        let table = [(Written::Nothing, [false, false]), (Written::Always, [true, true]), (Written::NonZero, [false, true]), (Written::Zero, [true, false])];
        for (written, expected) in table {
            assert_eq!([written.applies(0), written.applies(u32::MAX)], expected, "{written:?}");
        }
    }

    proptest! {
        /// 引数は、初めの四つを同じ番のレジスタ (小数は XMM の下の半分) から、残りをスタックの順に取る。足りないスタックは断る。
        #[test]
        fn values_come_from_registers_then_the_stack(params in prop::collection::vec(shapes(), 0..10), integers: [u64; REGISTERS], floats: [u128; REGISTERS], stack in prop::collection::vec(any::<u64>(), 8)) {
            let function = takes(params.clone());
            let needed = spilled(&function);
            prop_assert_eq!(needed, params.len().saturating_sub(REGISTERS));
            let values = gather(&function, integers, floats, &stack).unwrap();
            prop_assert_eq!(values.len(), params.len());
            let mut pushed = stack.iter();
            for (index, (param, value)) in params.iter().zip(&values).enumerate() {
                let expected = match (integers.get(index), floats.get(index)) {
                    (Some(_), Some(float)) if matches!(param, Value::Single | Value::Double) => u64::try_from(float & u128::from(u64::MAX)).unwrap(),
                    (Some(integer), _) => *integer,
                    _ => *pushed.next().unwrap(),
                };
                prop_assert_eq!(*value, expected);
            }
            if needed > 0 {
                prop_assert_eq!(gather(&function, integers, floats, &stack[..needed.saturating_sub(1)]), None);
            }
        }

        /// どの値でも、引数を狭めるのは、引数の数だけの結果か理由のある拒みになる。
        #[test]
        fn lowering_answers_every_value(params in prop::collection::vec(shapes(), 0..8), values in prop::collection::vec(any::<u64>(), 8)) {
            let function = takes(params.clone());
            let values = &values[..params.len()];
            if let Ok(args) = lower(&function, values) {
                prop_assert_eq!(args.len(), params.len());
            }
        }

        /// ハンドルの並びは、狭めて広げると元に戻る。書くだけの写しの初めの中身は 0 で、書いた分だけが広がって戻る。
        #[test]
        fn copies_come_back(handles in prop::collection::vec(any::<i32>(), 0..6)) {
            let wide: Vec<u8> = handles.iter().flat_map(|handle| i64::from(*handle).to_le_bytes()).collect();
            let narrow: Vec<u8> = handles.iter().flat_map(|handle| handle.to_le_bytes()).collect();
            let copy = |direction| Copy { at: 0, kind: Kind::Handle, count: handles.len(), direction };
            prop_assert_eq!(copy(Direction::Read).narrowed(&wide), Ok(narrow.clone()));
            prop_assert_eq!(copy(Direction::Both).narrowed(&wide), Ok(narrow.clone()));
            prop_assert_eq!(copy(Direction::Write).narrowed(&wide), Ok(vec![0; narrow.len()]));
            let mut back = vec![0xCC; wide.len()];
            prop_assert_eq!(copy(Direction::Write).widened(&narrow, &mut back), Ok(()));
            prop_assert_eq!(back, wide);
        }

        /// 構造体の並びも、欄は戻り、欄の間は変わらない。
        #[test]
        fn structures_come_back(words in prop::collection::vec(any::<u32>(), 36)) {
            let copy = Copy { at: 0, kind: Kind::Struct("STARTUPINFOW"), count: 2, direction: Direction::Both };
            let (narrow_len, wide_len) = copy.lengths().unwrap();
            let narrow: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).take(narrow_len).collect();
            let mut wide = vec![0xCC; wide_len];
            prop_assert_eq!(copy.widened(&narrow, &mut wide), Ok(()));
            prop_assert_eq!(copy.narrowed(&wide), Ok(narrow));
            // cb の後ろの 4 バイトのすき間。
            for one in wide.chunks_exact(wide_len / 2) {
                prop_assert_eq!(&one[4..8], &[0xCC; 4]);
            }
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(500))]

        /// 整数の引数だけの関数は、[`gather`] と同じ値になる。
        #[test]
        fn integer_arguments_are_gathered_like_any_other(count in 0usize..12, registers: [u64; REGISTERS], mut stack in prop::collection::vec(any::<u64>(), 0..10)) {
            let function = takes(vec![Value::Plain(Kind::Opaque); count]);
            stack.truncate(stacked(count));
            prop_assert_eq!(integer_values(count, registers, &stack), gather(&function, registers, [0; REGISTERS], &stack));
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
