//! W の文字の関数の純な規則の証明。

use super::float_bytes;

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
