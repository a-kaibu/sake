use proptest::prelude::*;
use sake_winapi::guest::Va;

use super::{contents, made, release};
use crate::fixture::Fake;

proptest! {
    #[test]
    fn a_made_string_reads_back(bytes in prop::collection::vec(any::<u8>(), 0..64)) {
        let mut machine = Fake::new();
        let string = made(&mut machine, &bytes).unwrap();
        prop_assert_eq!(contents(&mut machine, Va::new(string)).unwrap(), bytes);
        release(&mut machine, Va::new(string)).unwrap();
        prop_assert!(machine.blocks.is_empty());
    }
}
