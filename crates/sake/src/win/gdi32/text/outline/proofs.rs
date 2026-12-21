//! W の文字の関数の純な規則の証明。

use super::{float_bytes, resolved_charset};
use crate::run::CodePage;

/// 任意の文字集合とコードページで、932 の画面の DEFAULT_CHARSET (1) と SHIFTJIS_CHARSET (0x80) だけが 0x80 になること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_resolved_charset() {
    let charset: u8 = kani::any();
    assert_eq!(resolved_charset(charset, CodePage::Western), None);
    let want = if charset == 1 || charset == 0x80 { Some(0x80) } else { None };
    assert_eq!(resolved_charset(charset, CodePage::Japanese), want);
}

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
