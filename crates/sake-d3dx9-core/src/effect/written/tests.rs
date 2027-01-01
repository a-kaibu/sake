use proptest::prelude::*;

use super::{Patch, Placed, Record, Values};

#[test]
fn writes_are_remembered_until_settled() {
    let mut values = Values::new(vec![1, 2, 3]);
    assert_eq!(values.written().count(), 0);
    for (at, word) in [(1..2, 1), (0..1, 0), (1..2, 1)] {
        assert_eq!(values.store(at, vec![Patch::whole(word, 7)]), Some(()));
    }
    assert_eq!(values.store(2..4, Vec::new()), None);
    assert_eq!(values.store(0..1, vec![Patch::whole(1, 0)]), None);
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
    assert_eq!(values.store(0..2, vec![Patch::whole(0, 9)]), Some(()));
    assert_eq!(values.place(1, 5), Some(Placed::Recorded));
    assert_eq!(values.text(0, b"a".to_vec()), None);
    assert_eq!(values.call(Record::Overwritten(1)), None);
    assert_eq!((values.all(), values.written().count()), (&[1, 2][..], 0));
    assert_eq!(values.records().iter().filter_map(Record::held).collect::<Vec<_>>(), [5]);
    assert_eq!(values.finish().map(|records| records.len()), Some(4));
    assert_eq!(values.place(1, 5), Some(Placed::Swapped(2)));
    assert_eq!(values.place(1, 5), Some(Placed::Same));
    assert_eq!(values.record(), Some(Vec::new()));
    assert_eq!(values.place(1, 0), Some(Placed::Recorded));
    values.abandon();
    assert!(!values.recording());
    assert_eq!(values.record(), Some(vec![Record::Texture { at: 1, object: 0 }]));
}

proptest! {
    #[test]
    fn a_patch_keeps_the_other_bits(held: u32, mask: u32, bits: u32, boolean: bool) {
        let mut values = Values::new(vec![held]);
        prop_assert_eq!(values.store(0..1, vec![Patch { word: 0, mask, bits, boolean }]), Some(()));
        let merged = (held & !mask) | (bits & mask);
        let wanted = if boolean { u32::from(merged != 0) } else { merged };
        prop_assert_eq!(values.all(), &[wanted][..]);
    }
}
