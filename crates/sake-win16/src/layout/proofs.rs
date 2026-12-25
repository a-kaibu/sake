//! 欄の値の Kani の証明。

use super::{clamped, halves, signed};

/// 16 ビットの値は広げて戻すと変わらず、32 ビットの符号つきの値は 16 ビットに入る限り変わらず、入らなければ近い端になる。
#[kani::proof]
#[kani::unwind(1)]
fn plain_values_survive_both_ways() {
    let (thin, wide): (u16, u32) = kani::any();
    assert!(clamped(signed(thin)) == thin && halves(u32::from(thin)) == (thin, 0));
    let (value, back) = (wide as i32, signed(clamped(wide)) as i32);
    let end = if value < -0x8000 { -0x8000 } else if value > 0x7FFF { 0x7FFF } else { value };
    assert!(back == end);
    let (lower, upper) = halves(wide);
    assert!(u32::from(lower) == wide % 0x1_0000 && u32::from(upper) == wide / 0x1_0000);
}
