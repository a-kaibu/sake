//! 文字の幅の関数の純な規則の証明。

use super::{Reading, Shape, byte_range, float_bytes, no_dc_error, none_listed, numbered, sixteenth_bytes, unit_range};
use crate::win::error::WinError;

/// 任意の 32 ビットの画素の数で、16 ビットに収まる値だけが、読み戻すと同じ値の浮動小数点になること。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_pixels_as_float() {
    let pixels: i32 = kani::any();
    match float_bytes(pixels) {
        Some(bytes) => {
            let back = f32::from_le_bytes(bytes);
            assert!((-32768..=32767).contains(&pixels));
            assert!(f64::from(back) == f64::from(pixels));
        }
        None => assert!(!(-32768..=32767).contains(&pixels)),
    }
}

/// 任意の 32 ビットの画素の数で、16 ビットに収まる値だけが、ちょうど 16 分の 1 の値になること。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_pixels_as_sixteenth() {
    let pixels: i32 = kani::any();
    match sixteenth_bytes(pixels) {
        Some(bytes) => {
            assert!((-32768..=32767).contains(&pixels));
            assert!(f64::from(f32::from_le_bytes(bytes)) * 16.0 == f64::from(pixels));
        }
        None => assert!(!(-32768..=32767).contains(&pixels)),
    }
}

/// 任意の範囲で、受け取る A の範囲は 256 個までで 2 バイトの字の先のバイトが一つ、W の範囲は逆でなく、
/// DC でないハンドルのエラーは受け取れない範囲なら必ず ERROR_INVALID_PARAMETER になること。
#[kani::proof]
#[kani::unwind(3)]
fn gdi_width_ranges() {
    let (first, last): (u32, u32) = kani::any();
    let double = kani::any();
    if byte_range(first, last, double) {
        assert!(first <= last && last - first <= 0xFF && last <= 0xFFFF);
        assert!(double || last <= 0xFF);
        assert!(first / 256 == last / 256);
    }
    assert!(!byte_range(first, last, false) || byte_range(first, last, true));
    assert!(unit_range(first, last, Shape::Sides) == (first <= last));
    assert!(unit_range(first, last, Shape::Whole) == (first <= last && last <= 0xFFFF));
    if first > last {
        for reading in [Reading::Bytes, Reading::Units] {
            assert!(no_dc_error((first, last), reading, Shape::Sides) == WinError::INVALID_PARAMETER);
        }
    }
    assert!(no_dc_error((first, last), Reading::Bytes, Shape::Whole) == WinError::INVALID_PARAMETER);
    assert!((no_dc_error((first, last), Reading::Units, Shape::FloatSides) == WinError::INVALID_HANDLE) == (first <= last));
}

/// 任意の初めの番号と何番目かで、番号は 16 ビットに収まる和だけ。0 個の答えは、送り幅の関数だけが TRUE。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_listed_glyphs() {
    let (first, at): (u32, u32) = kani::any();
    let sum = u64::from(first) + u64::from(at);
    assert_eq!(numbered(first, at).map(u64::from), if sum <= 0xFFFF { Some(sum) } else { None });
    assert!(none_listed(Shape::Whole) == 1 && none_listed(Shape::Sides) == 0);
}
