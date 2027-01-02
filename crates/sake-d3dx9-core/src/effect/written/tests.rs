use proptest::prelude::*;

use super::{Patch, Placed, Record, Texture, Values};

#[test]
fn writes_are_remembered_until_settled() {
    let mut values = Values::new(vec![1, 2, 3]);
    assert_eq!(values.written().count(), 0);
    for (at, word) in [(1..2, 1), (0..1, 0), (1..2, 1)] {
        assert_eq!(values.store(at, vec![Patch { word, bits: 7, ..Patch::WHOLE }]), Some(()));
    }
    assert_eq!(values.store(2..4, Vec::new()), None);
    assert_eq!(values.store(0..1, vec![Patch { word: 1, bits: 0, ..Patch::WHOLE }]), None);
    assert_eq!(values.written().collect::<Vec<_>>(), [1..2, 0..1]);
    assert_eq!((values.all(), values.get(0..1)), (&[7, 7, 3][..], Some(&[7][..])));
    values.settle();
    assert_eq!(values.written().count(), 0);
}

#[test]
fn nothing_changes_while_recording() {
    let mut values = Values::new(vec![1, 2]);
    assert_eq!(values.finish(), None);
    assert_eq!(values.text(0, b"a".to_vec()), Some(b"a".to_vec()));
    assert_eq!(values.call(Record::Overwritten(1)), Some(Record::Overwritten(1)));
    assert_eq!(values.record(), Some(Vec::new()));
    assert!(values.recording());
    assert_eq!(values.record(), None);
    assert_eq!(values.store(0..2, vec![Patch { word: 0, bits: 9, ..Patch::WHOLE }]), Some(()));
    assert_eq!(values.place(Texture { at: 1, object: 5 }), Some(Placed::Recorded));
    assert_eq!(values.text(0, b"a".to_vec()), None);
    assert_eq!(values.call(Record::Overwritten(1)), None);
    assert_eq!((values.all(), values.written().count()), (&[1, 2][..], 0));
    assert_eq!(values.records().iter().filter_map(Record::held).collect::<Vec<_>>(), [5]);
    assert_eq!(values.finish().map(|records| records.len()), Some(4));
    assert_eq!(values.place(Texture { at: 1, object: 5 }), Some(Placed::Swapped(2)));
    assert_eq!(values.place(Texture { at: 1, object: 5 }), Some(Placed::Same));
    assert_eq!(values.record(), Some(Vec::new()));
    assert_eq!(values.place(Texture { at: 1, object: 0 }), Some(Placed::Recorded));
    values.abandon();
    assert!(!values.recording());
    assert_eq!(values.record(), Some(vec![Record::Texture(Texture { at: 1, object: 0 })]));
}

proptest! {
    #[test]
    fn a_recording_returns_what_was_stored(words in proptest::collection::vec((0_u32..4, any::<u32>()), 0..8)) {
        let mut values = Values::new(vec![0; 4]);
        prop_assert_eq!(values.record(), Some(Vec::new()));
        for &(word, bits) in &words {
            prop_assert_eq!(values.store(0..4, vec![Patch { word, bits, ..Patch::WHOLE }]), Some(()));
        }
        prop_assert_eq!(values.finish().map(|records| records.len()), Some(words.len()));
        prop_assert_eq!((values.finish(), values.all()), (None, &[0; 4][..]));
    }

    #[test]
    fn a_patch_keeps_the_other_bits(held: u32, mask: u32, bits: u32, boolean: bool) {
        let mut values = Values::new(vec![held]);
        prop_assert_eq!(values.store(0..1, vec![Patch { word: 0, mask, bits, boolean }]), Some(()));
        let merged = (held & !mask) | (bits & mask);
        let wanted = if boolean { u32::from(merged != 0) } else { merged };
        prop_assert_eq!(values.all(), &[wanted][..]);
    }
}

proptest! {
    #[test]
    fn a_loan_keeps_what_the_caller_would_record(own: bool, caller: bool, word in 0u32..3, bits: u32) {
        let mut values = Values::new(vec![1, 2, 3]);
        if own {
            prop_assert!(values.record().is_some());
        }
        let patch = Patch { word, bits, ..Patch::WHOLE };
        let loan = values.lend(caller);
        prop_assert_eq!(values.store(0..3, vec![patch]), Some(()));
        let made = values.give_back(loan);
        // 記録と値は呼んだ効果の記録中かだけで決まり、持ち主の記録は変わらない。
        prop_assert_eq!(made, caller.then(|| Record::Words { start: 0, end: 3, patches: vec![patch] }).into_iter().collect::<Vec<_>>());
        let mut expected = [1, 2, 3];
        if !caller {
            expected[usize::try_from(word).unwrap()] = bits;
        }
        prop_assert_eq!(values.all(), &expected[..]);
        prop_assert_eq!((values.recording(), values.records().len()), (own, 0));
    }
}
