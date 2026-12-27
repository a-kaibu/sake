/// CreateBitmap・SetBitmapBits の白黒の行の幅: 偶数バイトで、幅のビットを収める最小の 16 ビットの倍数。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_mono_stride() {
    let width: u32 = kani::any();
    kani::assume(width <= u32::MAX - 15);
    let stride = u64::from(super::stride(width));
    let bits = u64::from(width);
    assert_eq!(stride % 2, 0);
    assert!(stride * 8 >= bits);
    assert!(stride * 8 < bits + 16);
}
