//! 地域の番号と名前の形の見分け方の証明。Windows 実機との照合は guest/localeids.c と guest/localetab.c の縦断試験。

use super::{folded, is_default, well_formed};

/// 既定の地域を指す番号は、実機で既定の地域になった 17 個だけ。
#[kani::proof]
#[kani::unwind(18)]
fn default_locale_ids() {
    const DEFAULTS: [u32; 17] = [0, 0x400, 0x800, 0xC00, 0x1000, 0x2000, 0x2400, 0x2800, 0x2C00, 0x3000, 0x3400, 0x3800, 0x3C00, 0x4000, 0x4400, 0x4800, 0x4C00];
    let id: u32 = kani::any();
    assert!(is_default(id) == DEFAULTS.contains(&id));
}

/// 比べる形は、英字の大小と `_`・`-` だけを同じにする。
#[kani::proof]
#[kani::unwind(1)]
fn folded_name_units() {
    let (one, two): (u16, u16) = (kani::any(), kani::any());
    let letter = |unit: u16| u8::try_from(unit).is_ok_and(|byte| byte.is_ascii_alphabetic());
    let joiner = |unit: u16| unit == 0x2D || unit == 0x5F;
    let same = one == two || (letter(one) && letter(two) && one ^ two == 0x20) || (joiner(one) && joiner(two));
    assert!((folded(one) == folded(two)) == same);
}

/// 10 単位までの全ての名前で、形の正しさは位置ごとの見本と同じ。
#[kani::proof]
#[kani::unwind(12)]
fn locale_name_shapes() {
    let units: [u16; 10] = kani::any();
    let name = kani::slice::any_slice_of_array(&units);
    let length = name.len();
    let joiner = |at: usize| name[at] == 0x2D || name[at] == 0x5F;
    let mut good = length >= 2;
    // 前の区切りの次の位置。
    let mut begin = 0;
    for at in 0..length {
        if joiner(at) {
            good &= at > begin && at + 1 < length;
            begin = at + 1;
        } else {
            good &= u8::try_from(name[at]).is_ok_and(|byte| byte.is_ascii_alphanumeric()) && at - begin < 8;
        }
    }
    assert!(well_formed(name) == good);
}
