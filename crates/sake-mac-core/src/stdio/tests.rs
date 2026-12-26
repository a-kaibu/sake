use proptest::prelude::*;

use super::{BUFFER, Buffer, CLASS, Function};

#[test]
fn numbers_and_functions_match() {
    for (at, function) in (0_u32..).zip(Function::ALL) {
        assert_eq!(function.number(), CLASS + at);
        assert_eq!(Function::from_number(function.number()), Some(function));
    }
    for other in [0, CLASS - 1, CLASS + 9, 0x200_0000] {
        assert_eq!(Function::from_number(other), None);
    }
}

/// macOS の答え: ちょうど一杯は溜め、超えれば一杯の分を書く。
#[test]
fn a_full_buffer_waits_for_more() {
    let mut buffer = Buffer::default();
    assert!(buffer.is_empty());
    assert_eq!(buffer.push(&[1; BUFFER]), Vec::<u8>::new());
    assert!(!buffer.is_empty());
    assert_eq!(buffer.push(&[2]), vec![1; BUFFER]);
    assert_eq!(buffer.take(), [2]);
    assert_eq!(buffer.push(&vec![3; 2 * BUFFER]).len(), BUFFER);
    assert_eq!(buffer.take().len(), BUFFER);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn what_is_written_and_held_is_what_was_given(pieces in prop::collection::vec((any::<u8>(), 0..3 * BUFFER), 0..8)) {
        let (mut buffer, mut given, mut written) = (Buffer::default(), Vec::new(), Vec::new());
        for (byte, length) in pieces {
            let piece = vec![byte; length];
            given.extend_from_slice(&piece);
            let out = buffer.push(&piece);
            prop_assert_eq!(out.len() % BUFFER, 0);
            written.extend_from_slice(&out);
            // 溜まる長さは 1 から一杯まで (何も来ていないときだけ 0)
            let held = given.len().saturating_sub(written.len());
            prop_assert!(held <= BUFFER && (held > 0 || given.is_empty()));
        }
        written.extend(buffer.take());
        prop_assert!(buffer.is_empty());
        prop_assert_eq!(written, given);
    }
}
