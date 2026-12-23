//! 成分の倍率の Kani の証明。

use super::Component;

/// 小さい整数の色と法線は -1 から 1 (符号の無い型は 0 から 1) に入って大きさの順を守り、数は値のまま。
#[kani::proof]
#[kani::unwind(1)]
fn gl_component_integers() {
    let (a, b): (i8, i8) = kani::any();
    assert!(-1.0 <= a.color() && a.color() <= 1.0 && (a < b) == (a.color() < b.color()));
    assert!(a.normal() == a.color() && a.number() == f32::from(a));
    let (a, b): (u8, u8) = kani::any();
    assert!(0.0 <= a.color() && a.color() <= 1.0 && (a < b) == (a.color() < b.color()) && a.number() == f32::from(a));
    let (a, b): (i16, i16) = kani::any();
    assert!(-1.0 <= a.color() && a.color() <= 1.0 && (a >= b || a.color() < b.color()));
    assert!(-1.0 <= a.normal() && a.normal() <= 1.0 && a.number() == f32::from(a));
    let (a, b): (u16, u16) = kani::any();
    assert!(0.0 <= a.color() && a.color() <= 1.0 && (a >= b || a.color() < b.color()) && a.number() == f32::from(a));
}

/// 32 ビットの整数の数は処理系の変換と同じで、単精度と倍精度は渡したビットと一度の丸め。
#[kani::proof]
#[kani::unwind(13)]
fn gl_component_words() {
    let (signed, unsigned, single, double): (i32, u32, f32, f64) = kani::any();
    assert!(signed.number() == signed as f32 && unsigned.number() == unsigned as f32);
    assert!((-1.000_001..=1.000_001).contains(&signed.color()) && (0.0..=1.000_001).contains(&unsigned.color()));
    assert!([single.color(), single.normal(), single.number()].map(f32::to_bits) == [single.to_bits(); 3]);
    let host = double as f32;
    assert!(double.is_nan() || double.color().to_bits() == host.to_bits() && double.number().to_bits() == host.to_bits() && double.normal().to_bits() == host.to_bits());
}
