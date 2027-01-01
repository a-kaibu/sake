use proptest::prelude::*;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どんな中身にも答えを持ち、二バイトに足りない塊は読み足りないと答える。
    #[test]
    fn broken_blocks_answer(data in proptest::collection::vec(any::<u8>(), 0..64)) {
        let answered = color_space(&data);
        if data.len() < 2 {
            prop_assert_eq!(&answered, &Err(Profiles::Broken(Fault::Short)));
        }
        if matches!(&answered, Ok(Some(_))) {
            prop_assert!(data.starts_with(b"II") || data.starts_with(b"MM"));
        }
    }
}
