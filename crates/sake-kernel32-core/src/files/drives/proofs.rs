//! ドライブの並びの全ての値の証明。

use super::{Drives, mask};

/// ドライブの文字のビットは、立てた英大文字だけのビット。
#[kani::proof]
#[kani::unwind(4)]
fn drive_masks() {
    let letters: [u8; 2] = kani::any();
    let held_mask = mask(&letters);
    let bit: u32 = kani::any();
    kani::assume(bit < 32);
    let held = letters.iter().any(|letter| letter.is_ascii_uppercase() && u32::from(letter - b'A') == bit);
    assert_eq!(held_mask >> bit & 1 == 1, held);
    assert_eq!(mask(b"C"), 4);
}

/// GetLogicalDriveStringsA は、後ろの 0 まで入る根だけを書き、全て書くときだけ並びの長さを返す。機械の持てる 26 個までの
/// ドライブと任意の大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn drive_strings_answers() {
    let (count, size): (u32, u32) = (kani::any(), kani::any());
    kani::assume(count <= 26);
    let answer = Drives(count).strings_in(size);
    assert!(answer.written <= count);
    assert!(answer.written == 0 || answer.written * 4 + 1 <= size);
    assert!(answer.written == count || (answer.written + 1) * 4 + 1 > size);
    assert_eq!(answer.returned, if answer.written == count { count * 4 } else { count * 4 + 1 });
}
