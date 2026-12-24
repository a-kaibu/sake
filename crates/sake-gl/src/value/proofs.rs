//! 読む値の型の変え方の Kani の証明。

use super::Value;

/// 整数と真偽の値はどの型で読んでも同じ数、浮動小数の値は四捨五入、色は 0 と 1 を両端にする。
#[kani::proof]
#[kani::unwind(3)]
fn gl_value_forms() {
    let (int, on, float): (i32, bool, f32) = kani::any();
    let value = Value::Int(int);
    assert!(value.integer() == int && value.double() == f64::from(int) && value.float() == int as f32 && value.boolean() == (int != 0));
    let value = Value::Bool(on);
    assert!(value.integer() == i32::from(on) && value.double() == f64::from(value.integer()) && value.float() == f32::from(u8::from(on)) && value.boolean() == on);
    for value in [Value::Float(float), Value::Color(float)] {
        assert!(value.float().to_bits() == float.to_bits() && value.boolean() == (float != 0.0));
        assert!(float.is_nan() || value.double() == f64::from(float));
    }
    let inside = float.abs() < 2_147_483_648.0;
    assert!(!inside || (f64::from(Value::Float(float).integer()) - f64::from(float)).abs() <= 0.5);
    assert!(inside || Value::Float(float).integer() == i32::MIN);
    assert!(!(0.0..=1.0).contains(&float) || (0..=2_147_482_496).contains(&Value::Color(float).integer()));
}
