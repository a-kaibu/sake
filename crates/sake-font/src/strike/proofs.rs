//! 埋め込みビットマップの点の場所の証明。

/// 任意の幅と、その中の位置で、点の場所がビットの列の y × 幅 + x 番目 (バイトの上位のビットから) であること。
#[kani::proof]
#[kani::unwind(4)]
fn gdi_strike_bit_place() {
    let (width, x, y): (u8, u8, u8) = (kani::any(), kani::any(), kani::any());
    kani::assume(x < width);
    let (byte, mask) = super::bit_place(width, super::Dot { x, y });
    assert_eq!(mask.count_ones(), 1);
    let bit = usize::try_from(mask.leading_zeros()).unwrap();
    assert_eq!(byte * 8 + bit, usize::from(y) * usize::from(width) + usize::from(x));
}
