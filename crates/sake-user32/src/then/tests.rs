use super::Wait;
use sake_save::{LoadError, read};

/// GetWindowTextA の入れ物の大きさは正なので、0 の保存は壊れている。
#[test]
fn an_empty_text_buffer_is_refused() {
    let bytes = b"sake\x01\x03\x10\x01\x0e\x01\x01\x01\x02\x02\x80\x20\x03\x02\x80\x20\x04\x01\x00";
    assert_eq!(read::<Wait>(bytes), Err(LoadError::Malformed));
}
