use proptest::prelude::*;

use super::{Content, content};

/// 位置 `at` に印 `mark` を持つ "MZ" のファイル。
fn image(at: u8, mark: &[u8]) -> Vec<u8> {
    let mut file = vec![0; usize::from(at)];
    file.resize(usize::from(at).max(0x40), 0);
    file.extend_from_slice(mark);
    file.splice(0..2, *b"MZ");
    let place = u32::try_from(usize::from(at).max(0x40)).unwrap_or(0x40);
    file.splice(0x3C..0x40, place.to_le_bytes());
    file
}

proptest! {
    #[test]
    fn only_the_marks_make_a_file_special(at in any::<u8>(), bytes in proptest::collection::vec(any::<u8>(), 0..80)) {
        prop_assert_eq!(content(&image(at, b"PE\0\0")), Content::Executable);
        prop_assert_eq!(content(&image(at, b"NE")), Content::Executable);
        prop_assert_eq!(content(&image(at, b"XX")), Content::Plain);
        let marked = [b"MZ".as_slice(), b"BM", b"RIFF", &[0, 0, 1, 0], &[0, 0, 2, 0]].iter().any(|start| bytes.starts_with(start));
        if !marked {
            prop_assert_eq!(content(&bytes), Content::Plain);
        }
    }
}
