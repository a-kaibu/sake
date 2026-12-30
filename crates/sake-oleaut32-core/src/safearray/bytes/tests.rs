use proptest::prelude::*;
use sake_winapi::guest::Va;

use super::{contents, make};
use crate::fixture::Fake;

proptest! {
    /// 作ったバイトの配列の中身は元のもの。NULL の配列は断る。
    #[test]
    fn a_byte_array_gives_back_its_contents(bytes in prop::collection::vec(any::<u8>(), 0..64)) {
        let mut fake = Fake::new();
        let made = make(&mut fake, &bytes).unwrap();
        prop_assert_eq!(contents(&mut fake, Va::new(made)).unwrap(), bytes);
        prop_assert!(contents(&mut fake, Va::new(0)).is_err());
    }
}
