//! STATSTG の性質。

use super::status;

/// STATSTG: 任意の大きさで、種類と大きさの語の他は全て 0。
#[kani::proof]
#[kani::unwind(73)]
fn ole_stream_status() {
    let size: u32 = kani::any();
    let words = status(size);
    let mut index = 0;
    while index < words.len() {
        let expected = match index {
            4 => 2,
            8..=11 => size.to_le_bytes()[index - 8],
            _ => 0,
        };
        assert_eq!(words[index], expected);
        index += 1;
    }
}
