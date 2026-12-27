use proptest::prelude::*;
use sake_kernel32_core::word::Word;

use super::{Field, Layout, array};

fn word() -> impl Strategy<Value = Word> {
    prop_oneof![Just(Word::Narrow), Just(Word::Wide)]
}

proptest! {
    #[test]
    fn every_placed_value_is_found_at_its_address(word in word(), base in any::<u32>(), header in 0_usize..40,
                                                  values in proptest::collection::vec(proptest::collection::vec(any::<u8>(), 0..20), 0..6)) {
        let mut layout = Layout::new(word, base, header);
        let placed: Vec<Field> = values.iter().map(|value| layout.blob(value).unwrap()).collect();
        let bytes = layout.finish(&vec![0xee; header]).unwrap();
        prop_assert_eq!(bytes.len().is_multiple_of(8) || values.iter().all(Vec::is_empty), true);
        for (value, field) in values.iter().zip(placed) {
            let Field::Record(fields) = field else { return Err(TestCaseError::fail("blob が構造体でない")) };
            let [Field::Word(size), Field::Pointer(at)] = fields[..] else { return Err(TestCaseError::fail("blob の欄が違う")) };
            prop_assert_eq!(usize::try_from(size).unwrap(), value.len());
            if value.is_empty() {
                prop_assert_eq!(at, 0);
            } else {
                let start = usize::try_from(at.wrapping_sub(base)).unwrap();
                prop_assert_eq!(start % 8, 0);
                prop_assert_eq!(&bytes[start..][..value.len()], value.as_slice());
            }
        }
    }

    /// DWORD・番地・DWORD の構造体の列は、番地の境に揃い、末尾も境まで詰める。
    #[test]
    fn records_are_aligned_to_their_largest_field(word in word(), items in proptest::collection::vec(any::<[u32; 3]>(), 0..5)) {
        let records: Vec<Field> = items.iter().map(|&[a, p, b]| Field::Record(vec![Field::Word(a), Field::Pointer(p), Field::Word(b)])).collect();
        let bytes = array(word, &records);
        let (size, pointer, last) = match word {
            Word::Narrow => (12, 4, 8),
            Word::Wide => (24, 8, 16),
        };
        prop_assert_eq!(Some(bytes.len()), items.len().checked_mul(size));
        for (chunk, [a, p, b]) in bytes.chunks_exact(size).zip(items) {
            let read = |at: usize| u32::from_le_bytes(chunk[at..][..4].try_into().unwrap());
            prop_assert_eq!([read(0), read(pointer), read(last)], [a, p, b]);
            if word == Word::Wide {
                prop_assert_eq!(read(pointer.wrapping_add(4)), 0);
            }
        }
        prop_assert!(records.iter().all(|record| record.alignment(word) == pointer));
    }
}
