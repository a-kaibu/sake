//! 一字の画素の純な関数の証明。

use super::pixels;

/// 任意の 32 ビットの標本の範囲と 1・2・4・8 の標本の数で、画素の範囲が標本の範囲を含む最も狭いものであること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_form_pixels() {
    let (start, end) = (i64::from(kani::any::<i32>()), i64::from(kani::any::<i32>()));
    let samples = 1i64 << (kani::any::<u8>() & 3);
    let got = pixels(&(start..end), samples);
    assert!(got.start * samples <= start && start < (got.start + 1) * samples);
    assert!((got.end - 1) * samples < end && end <= got.end * samples);
}
