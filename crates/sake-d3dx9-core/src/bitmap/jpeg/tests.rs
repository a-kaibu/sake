use proptest::prelude::*;

use super::ended;

/// 始まりの印、中に終わりの印の並びを持つ塊、走査、終わりの印。
const WHOLE: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0xFF, 0xD9, 0xFF, 0xDA, 0x00, 0x02, 0x12, 0xFF, 0x00, 0xD9, 0xFF, 0xD0, 0x34, 0xFF, 0xFF, 0xD9];

#[test]
fn a_file_ends_at_its_end_marker() {
    assert!(ended(WHOLE));
    for length in 0..WHOLE.len() {
        assert!(!ended(WHOLE.get(..length).unwrap_or_default()), "{length}");
    }
}

proptest! {
    #[test]
    fn bytes_after_the_end_marker_are_ignored(tail in prop::collection::vec(any::<u8>(), 0..32)) {
        let mut data = WHOLE.to_vec();
        data.extend(tail);
        prop_assert!(ended(&data));
    }

    #[test]
    fn any_bytes_are_walked_to_an_answer(data in prop::collection::vec(any::<u8>(), 0..64)) {
        // 走査の印の無い物は、終わらない。
        let answer = ended(&data);
        prop_assert!(!answer || data.windows(2).any(|pair| pair == [0xFF, 0xDA]));
    }
}
