use proptest::prelude::*;

use super::{Refusal, load, png_signature};

#[test]
fn a_file_of_no_container_is_refused_as_windows() {
    assert_eq!(load(&[0; 64]), Err(Refusal::Invalid));
    assert_eq!(load(&[]), Err(Refusal::Invalid));
    assert!(!png_signature(&[0; 8]));
}

proptest! {
    #[test]
    fn any_bytes_after_a_signature_are_answered(head in prop::sample::select(vec![&b"BM"[..], b"GIF89a", b"\x89PNG\r\n\x1a\n", b"\xff\xd8"]), tail in prop::collection::vec(any::<u8>(), 0..96)) {
        let data = [head, &tail].concat();
        if let Ok(loaded) = load(&data) {
            prop_assert_eq!(loaded.rows.len(), usize::try_from(loaded.size.1).unwrap_or(usize::MAX));
        }
    }
}
