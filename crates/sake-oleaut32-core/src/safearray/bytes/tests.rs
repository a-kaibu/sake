use super::Shape;
use proptest::prelude::*;
use sake_winapi::guest::Va;

use super::{contents, make};
use crate::fixture::Fake;
use crate::safearray::make::Heap;
use sake_winapi::word::Word;

proptest! {
    /// 作ったバイトの配列の中身は元のもの。NULL の配列は断る。
    #[test]
    fn a_byte_array_gives_back_its_contents(bytes in prop::collection::vec(any::<u8>(), 0..64), wide: bool) {
        let word = if wide { Word::Wide } else { Word::Narrow };
        let mut fake = Fake::new();
        let made = make(Heap { machine: &mut fake, word }, Shape::Bytes, &bytes).unwrap();
        prop_assert_eq!(contents(Heap { machine: &mut fake, word }, Va::new(made)).unwrap(), bytes);
        let null = contents(Heap { machine: &mut fake, word }, Va::new(0));
        prop_assert!(null.is_err());
    }
}
