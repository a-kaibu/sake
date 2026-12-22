//! 番号の順の比べ方の証明。大文字の写しと Windows 実機との照合は guest/localeids.c の縦断試験。

use std::cmp::Ordering;

use super::order;

/// 3 単位までの全ての組で、初めに違う単位の番号の順、無ければ長さの順。
#[kani::proof]
#[kani::unwind(5)]
fn ordinal_order() {
    let (ones, twos): ([u16; 3], [u16; 3]) = (kani::any(), kani::any());
    let one = kani::slice::any_slice_of_array(&ones);
    let two = kani::slice::any_slice_of_array(&twos);
    let shared = one.len().min(two.len());
    let mut expected = one.len().cmp(&two.len());
    for at in (0..shared).rev() {
        if one[at] < two[at] {
            expected = Ordering::Less;
        } else if one[at] > two[at] {
            expected = Ordering::Greater;
        }
    }
    assert!(order(one, two, false) == expected);
}
