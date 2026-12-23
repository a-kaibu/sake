//! 8.3 の名前の形の見分け方の証明。文字の写しと Windows 実機との照合は guest/localeids.c の縦断試験。

use super::dos_shaped;

/// 13 バイトまでの全ての名前で、形は点の位置から決まる。
#[kani::proof]
#[kani::unwind(15)]
fn dos_name_shapes() {
    let bytes: [u8; 13] = kani::any();
    let name = kani::slice::any_slice_of_array(&bytes);
    let length = name.len();
    let dots = name.iter().filter(|byte| **byte == b'.').count();
    let dot = name.iter().position(|byte| *byte == b'.').unwrap_or(length);
    let base = dot >= 1 && dot <= 8 && name[dot - 1] != b' ';
    let extension = dot == length || (length > dot + 1 && length - dot <= 4 && name[length - 1] != b' ');
    let special = length == 0 || (dots == length && length <= 2);
    assert!(dos_shaped(name) == (special || (dots <= 1 && base && extension)));
}
