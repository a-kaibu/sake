//! W の書体の列挙の、名前の欄の証明。

use super::field;

/// 4 単位の欄に、5 単位までの任意の名前を置くと、名前の単位が前から並び、後ろは 0 になること。
#[kani::proof]
#[kani::unwind(6)]
fn gdi_wide_name_field() {
    let units: [u16; 5] = kani::any();
    let length: usize = kani::any();
    kani::assume(length <= units.len());
    let field: [u16; 4] = field(&units[..length]);
    let at: usize = kani::any();
    kani::assume(at < field.len());
    assert_eq!(field[at], if at < length { units[at] } else { 0 });
}
