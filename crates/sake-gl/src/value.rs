//! glGet の値と、求めた型への変え方 (kikizake の opengl の defaults-*・set-values-*、Windows 実機)。

/// 状態の一つの値。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    /// 整数か列挙の語。
    Int(i32),
    /// 浮動小数点数。
    Float(f32),
    /// 色の成分・法線・奥行き。整数では 1.0 が最も大きい整数に当たる。
    Color(f32),
    /// 真偽。
    Bool(bool),
}

/// 色の成分を整数にする倍率 (2^31 より 1152 小さい)。
const COLOR_SCALE: f32 = 2_147_482_496.0;

/// 浮動小数点数を x86 の変換命令 (CVTTSS2SI) と同じ整数にする。
///
/// # 契約
/// - 後: 0 へ寄せた整数。範囲の外と NaN は 0x80000000 @test(integers_follow_the_measured_rules)
#[must_use]
#[expect(clippy::as_conversions, clippy::cast_possible_truncation, reason = "範囲を確かめた後の、0 へ寄せる変換は as だけが持つ")]
#[flux_rs::spec(fn(f32) -> i32)]
///
/// 篩型で絞らない: どの整数もありうる
pub const fn truncated(value: f32) -> i32 {
    if value >= -2_147_483_648.0 && value < 2_147_483_648.0 { value as i32 } else { i32::MIN }
}

/// 浮動小数点数を最も近い整数にする。
///
/// # 契約
/// - 後: 四捨五入 (半分は 0 から遠い方) した整数。範囲の外と NaN は 0x80000000 @test(integers_follow_the_measured_rules)
///
/// 篩型で絞らない: どの整数もありうる
#[must_use]
#[flux_rs::spec(fn(f32) -> i32)]
pub fn nearest(value: f32) -> i32 {
    truncated(value.round())
}

impl Value {
    /// glGetIntegerv の値。
    ///
    /// # 契約
    /// - 後: 整数はそのまま、浮動小数点数は [`nearest`]、色は 2147482496 倍を切り捨てた整数、真偽は 0 か 1 @test(integers_follow_the_measured_rules)
    ///
    /// 篩型で絞らない: どの整数もありうる
    #[must_use]
    #[flux_rs::spec(fn(Self) -> i32)]
    pub fn integer(self) -> i32 {
        match self {
            Value::Int(value) => value,
            Value::Float(value) => nearest(value),
            Value::Color(value) => truncated((value * COLOR_SCALE).floor()),
            Value::Bool(value) => i32::from(value),
        }
    }

    /// glGetDoublev の値。
    ///
    /// # 契約
    /// - 後: 同じ値の倍精度。真偽は 0 か 1 @test(floats_keep_the_value)
    #[must_use]
    pub fn double(self) -> f64 {
        match self {
            Value::Int(value) => f64::from(value),
            Value::Float(value) | Value::Color(value) => f64::from(value),
            Value::Bool(value) => f64::from(u8::from(value)),
        }
    }

    /// glGetFloatv の値。
    ///
    /// # 契約
    /// - 後: 最も近い単精度の値。真偽は 0 か 1 @test(floats_keep_the_value)
    #[must_use]
    pub fn float(self) -> f32 {
        match self {
            Value::Int(_) | Value::Bool(_) => crate::matrix::narrow(self.double()),
            Value::Float(value) | Value::Color(value) => value,
        }
    }

    /// glGetBooleanv の値。
    ///
    /// # 契約
    /// - 後: 0 でなければ `true` @test(floats_keep_the_value)
    #[must_use]
    pub fn boolean(self) -> bool {
        match self {
            Value::Int(value) => value != 0,
            Value::Float(value) | Value::Color(value) => value != 0.0,
            Value::Bool(value) => value,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Value, truncated};

    #[test]
    fn integers_follow_the_measured_rules() {
        let ints = [Value::Int(-5), Value::Float(2.5), Value::Float(-2.5), Value::Float(1e20), Value::Bool(true)].map(Value::integer);
        assert_eq!(ints, [-5, 3, -3, i32::MIN, 1]);
        assert_eq!([1.0, 0.0, -1.0, 2.0].map(|v| Value::Color(v).integer()), [2_147_482_496, 0, -2_147_482_496, i32::MIN]);
        assert_eq!([1.9, -1.9, f32::NAN, 3e9].map(truncated), [1, -1, i32::MIN, i32::MIN]);
    }

    #[test]
    fn floats_keep_the_value() {
        assert_eq!([Value::Int(16_777_217), Value::Bool(true), Value::Color(0.5)].map(Value::float), [16_777_216.0, 1.0, 0.5]);
        assert_eq!([Value::Int(16_777_217), Value::Bool(false), Value::Float(0.1)].map(Value::double), [16_777_217.0, 0.0, f64::from(0.1f32)]);
        assert_eq!([Value::Int(0), Value::Float(0.1), Value::Color(0.0), Value::Bool(true)].map(Value::boolean), [false, true, false, true]);
    }
}
