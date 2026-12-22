//! 一つの値の変換の Kani の証明。

use super::{Steps, divided, multiplied, widened};

/// 掛けた値は積の 1/255 の最も近い整数で、割り戻した値は 255 を超えず、透明度 255 では両方とも元の値。
#[kani::proof]
#[kani::unwind(1)]
fn alpha_multiplies_and_divides() {
    let (value, alpha): (u8, u8) = kani::any();
    let (small, product) = (i32::from(multiplied(value, alpha)), i32::from(value) * i32::from(alpha));
    assert!((2 * (small * 255 - product)).abs() <= 255 && small <= i32::from(alpha));
    let back = u32::from(divided(value, alpha));
    match alpha {
        0 => assert!(back == 0),
        255 => assert!(back == u32::from(value) && small == i32::from(value)),
        // 逆数を切り捨てるので、真の商より 1 まで小さい。
        _ => {
            let exact = u32::from(value) * 255 / u32::from(alpha);
            assert!(back == exact.min(255) || back + 1 == exact.min(256));
        }
    }
}

/// 5 ビットと 6 ビットの値は、上のビットを下に繰り返した 8 ビットになる。
#[kani::proof]
#[kani::unwind(1)]
fn fields_widen_by_repeating_bits() {
    let word: u16 = kani::any();
    let five = u32::from(word >> 10 & 31);
    assert!(u32::from(widened(word, 10, 5)) == five * 8 + five / 4);
    let six = u32::from(word >> 5 & 63);
    assert!(u32::from(widened(word, 5, 6)) == six * 4 + six / 16);
}

/// 段の番目は段の数より小さく、灰色について単調で、段の式と同じ。
#[kani::proof]
#[kani::unwind(1)]
fn gray_steps_fit_their_depth() {
    let gray: u8 = kani::any();
    let wide = u32::from(gray);
    assert!(u32::from(Steps::Two.of(gray)) == wide / 128);
    assert!(u32::from(Steps::Four.of(gray)) == (wide * 3 + 127) / 255);
    assert!(u32::from(Steps::FourOfSixteen.of(gray)) == ((wide >> 4) * 3 + 7) / 15);
    assert!(u32::from(Steps::Sixteen.of(gray)) == wide / 16);
    assert!(Steps::All.of(gray) == gray);
}
