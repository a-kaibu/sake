//! 探す名前の形の見分け方の証明。Windows 実機との照合は guest/searchpath.c と guest/mmioname.c の縦断試験。

use super::{blank, placed, trimmed, undotted};

/// 4 単位までの全ての名前で、所を決めているか・拡張子を足すか・終わりの点と空白を除く位置・空白だけかは、位置ごとの見本と同じ。
#[kani::proof]
#[kani::unwind(6)]
fn searched_name_shapes() {
    let units: [u16; 4] = kani::any();
    let name = kani::slice::any_slice_of_array(&units);
    let length = name.len();
    let cut = |unit: u16| unit == 0x5C || unit == 0x2F;
    let (mut first, mut dotted, mut end, mut unspaced) = (length, false, 0, 0);
    for at in 0..length {
        let unit = name[at];
        if cut(unit) {
            dotted = false;
            if first == length {
                first = at;
            }
        }
        dotted |= unit == 0x2E;
        if unit != 0x20 {
            unspaced = at + 1;
        }
        if unit != 0x20 && unit != 0x2E {
            end = at + 1;
        }
    }
    // 終わりの空白を除いた最後の部分が `.`・`..` なら、それは残る。
    let begins = |at: usize| at == 0 || cut(name[at - 1]);
    let dot = |back: usize| unspaced >= back && name[unspaced - back] == 0x2E;
    if dot(1) && (begins(unspaced - 1) || (dot(2) && begins(unspaced - 2))) {
        end = unspaced;
    }
    let dots = (first == 1 && name[0] == 0x2E) || (first == 2 && name[0] == 0x2E && name[1] == 0x2E);
    let drive = length >= 3 && name[1] == 0x3A && cut(name[2]);
    assert!(blank(name) == (unspaced == 0));
    assert!(placed(name) == (drive || (first < length && (first == 0 || dots))));
    assert!(undotted(name) == !dotted);
    assert!(trimmed(name).len() == end);
}
