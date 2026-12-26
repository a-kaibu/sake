use proptest::prelude::*;

use super::{Assertion, assertion, BUFFER, Buffer, CLASS, Function};

#[test]
fn numbers_and_functions_match() {
    for (at, function) in (0_u32..).zip(Function::ALL) {
        assert_eq!(function.number(), CLASS + at);
        assert_eq!(Function::from_number(function.number()), Some(function));
    }
    let past = CLASS + u32::try_from(Function::ALL.len()).unwrap();
    for other in [0, CLASS - 1, past, 0x200_0000] {
        assert_eq!(Function::from_number(other), None);
    }
}

/// macOS の答え (kikizake の組 dynamic): 小さな分はちょうど一杯まで溜め、大きな分はそのまま書く。
#[test]
fn whole_buffers_of_a_large_piece_are_written_at_once() {
    let mut buffer = Buffer::default();
    assert!(buffer.is_empty());
    assert_eq!(buffer.push(&vec![1; BUFFER - 1]), Vec::<u8>::new());
    assert!(!buffer.is_empty());
    assert_eq!(buffer.push(&[2]), Vec::<u8>::new());
    assert_eq!(buffer.push(&[3]).len(), BUFFER);
    assert_eq!(buffer.take(), [3]);
    assert_eq!(buffer.push(&vec![4; BUFFER]).len(), BUFFER);
    assert!(buffer.is_empty());
    assert_eq!(buffer.push(&vec![5; 20_000]).len(), BUFFER);
    assert_eq!(buffer.take().len(), 3616);
    buffer.push(b"out\n");
    assert_eq!(buffer.push(&vec![6; 40_000]).len(), 32_768);
    assert_eq!(buffer.take().len(), 7236);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn what_is_written_and_held_is_what_was_given(pieces in prop::collection::vec((any::<u8>(), 0..3 * BUFFER), 0..8)) {
        let (mut buffer, mut given, mut written) = (Buffer::default(), Vec::new(), Vec::new());
        for (byte, length) in pieces {
            let piece = vec![byte; length];
            given.extend_from_slice(&piece);
            written.extend(buffer.push(&piece));
            prop_assert!(given.len().saturating_sub(written.len()) <= BUFFER);
        }
        written.extend(buffer.take());
        prop_assert!(buffer.is_empty());
        prop_assert_eq!(written, given);
    }

    /// 小さな分ばかりなら、一杯の入れ物にさらに来たときだけ書くのと同じ。
    #[test]
    fn small_pieces_wait_for_more_than_a_buffer(lengths in prop::collection::vec(0..5000_usize, 0..20)) {
        let (mut buffer, mut given, mut written) = (Buffer::default(), 0_usize, 0_usize);
        for length in lengths {
            given = given.saturating_add(length);
            written = written.saturating_add(buffer.push(&vec![0; length]).len());
            let full = given.saturating_sub(1).checked_div(BUFFER).unwrap_or(0);
            prop_assert_eq!(written, full.saturating_mul(BUFFER));
        }
    }

    /// 番号は関数の表の順で、表の外の番号は何も指さない。
    #[test]
    fn a_number_names_one_function(offset in prop_oneof![0..64_u32, any::<u32>()]) {
        let listed = usize::try_from(offset).ok().and_then(|at| Function::ALL.get(at)).copied();
        prop_assert_eq!(Function::from_number(CLASS.wrapping_add(offset)), listed);
    }

    #[test]
    fn an_assertion_names_its_place(expression in "[a-z]{0,8}", function in prop::option::of("[a-z]{0,8}"), line: i32) {
        let message = assertion(Assertion { expression: expression.as_bytes(), function: function.as_deref().map(str::as_bytes), file: b"a.c", line });
        let expected = function.as_deref().map_or_else(|| format!("a.c:{line}: failed assertion `{expression}'\n"), |function| format!("Assertion failed: ({expression}), function {function}, file a.c, line {line}.\n"));
        prop_assert_eq!(message, expected.into_bytes());
    }
}
