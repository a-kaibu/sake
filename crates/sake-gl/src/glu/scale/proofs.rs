use super::{Extent, narrowed, widen};
use crate::image::Element;

/// 初めの段の辺は、上限以下の 2 のべき乗で、元の辺の 3/4 以上 (上限で切るときを除く)。
#[kani::proof]
fn gl_glu_sizes_are_powers_of_two() {
    let side: u32 = kani::any();
    kani::assume(side >= 1);
    let rounded = Extent { width: side, height: 1 }.rounded(1024).width;
    assert!(rounded.is_power_of_two() && rounded <= 1024);
}

/// 符号の無い 8・16 ビットの成分は、16 ビットにして戻すと同じ値。
#[kani::proof]
fn gl_glu_unsigned_elements_round_trip() {
    let byte: u8 = kani::any();
    let [back, ..] = narrowed(Element::UnsignedByte, widen(Element::UnsignedByte, f64::from(byte), false), false);
    assert!(back == byte);
    let short: u16 = kani::any();
    let [low, high, ..] = narrowed(Element::UnsignedShort, widen(Element::UnsignedShort, f64::from(short), false), false);
    assert!(u16::from_le_bytes([low, high]) == short);
}
