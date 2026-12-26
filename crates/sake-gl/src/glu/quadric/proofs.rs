use super::{DrawStyle, Normals, Orientation};

/// どの番号も、知らないと拒むか、同じ番号に戻る。
#[kani::proof]
fn gl_glu_quadric_numbers_round_trip() {
    let number: u32 = kani::any();
    assert!(DrawStyle::from_number(number).is_none_or(|style| style.number() == number));
    assert!(Normals::from_number(number).is_none_or(|normals| normals.number() == number));
    assert!(Orientation::from_number(number).is_none_or(|orientation| orientation.number() == number));
}
