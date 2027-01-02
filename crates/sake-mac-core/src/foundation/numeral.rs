//! `NSNumber` の値。読み方ごとの変換は macOS 26 の記録 (`guest/mac/golden/appkit-number.stdout`) の決まり。

use core::cmp::Ordering;

use sake_num::{Absent, OrAbsent as _};

use crate::format::general;

/// 作ったときの型を保った値。`BOOL` と、`int` などの符号のある整数は [`Numeral::Signed`]。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Numeral {
    /// 符号のある整数。
    Signed(i64),
    /// 符号の無い整数。
    Unsigned(u64),
    /// `float`
    Float(f32),
    /// `double`
    Double(f64),
}

/// 2^63。`NaN` と、負の整数でない値を符号の無い整数に読むと、この数になる。
const HALF: u64 = 1 << 63;

/// 絶対値が 2^127 未満の有限の値の、0 の向きに切り捨てた整数と、端数の有無。
struct Parts {
    whole: i128,
    fraction: bool,
}

/// `value` を分ける。2^127 以上と、有限でない値は `None`。
fn parts(value: f64) -> Option<Parts> {
    let bits = value.to_bits();
    let exponent = u32::try_from((bits >> 52) & 0x7FF).ok()?;
    if exponent >= 1150 {
        return None;
    }
    let mantissa = u128::from(bits & 0x000F_FFFF_FFFF_FFFF) | if exponent == 0 { 0 } else { 0x0010_0000_0000_0000 };
    // 値は mantissa * 2^(exponent - 1075)
    let (magnitude, fraction) = if let Some(up) = exponent.checked_sub(1075) {
        (mantissa.checked_shl(up)?, false)
    } else {
        let down = 1075_u32.saturating_sub(exponent.max(1));
        let magnitude = mantissa.checked_shr(down).absent(Absent::OutOfRange, 0);
        (magnitude, magnitude.checked_shl(down).absent(Absent::OutOfRange, 0) != mantissa)
    };
    let magnitude = i128::try_from(magnitude).ok()?;
    let whole = if value.is_sign_negative() { magnitude.checked_neg()? } else { magnitude };
    Some(Parts { whole, fraction })
}

impl Numeral {
    /// `longLongValue` と `integerValue`。`int` などはこの下の桁。
    ///
    /// # 契約
    /// - 後: 整数は 64 ビットのまま、実数は 0 の向きに切り捨て、入らない値と `NaN` は最も小さい整数 @test(sake-mac-core foundation::numeral::tests::whole_reals_wrap_and_the_rest_is_cut)
    #[must_use]
    pub fn signed(self) -> i64 {
        match self {
            Self::Signed(value) => value,
            Self::Unsigned(value) => value.cast_signed(),
            Self::Float(value) => Self::Double(f64::from(value)).signed(),
            Self::Double(value) => parts(value).and_then(|parts| i64::try_from(parts.whole).ok()).absent(Absent::OutOfRange, i64::MIN),
        }
    }

    /// `unsignedLongLongValue` と `unsignedIntegerValue`。記録の無い、負の無限大と絶対値が 2^127 以上の実数は `None`。
    ///
    /// # 契約
    /// - 後: 整数の値は 2^64 で割った余り、負の端数のある値と `NaN` は 2^63、正の無限大は最も大きい整数 @test(sake-mac-core foundation::numeral::tests::whole_reals_wrap_and_the_rest_is_cut)
    #[must_use]
    pub fn unsigned(self) -> Option<u64> {
        match self {
            Self::Signed(value) => Some(value.cast_unsigned()),
            Self::Unsigned(value) => Some(value),
            Self::Float(value) => Self::Double(f64::from(value)).unsigned(),
            Self::Double(value) if value.is_nan() => Some(HALF),
            Self::Double(value) if value.is_infinite() => value.is_sign_positive().then_some(u64::MAX),
            Self::Double(value) => {
                let parts = parts(value)?;
                if parts.fraction && value.is_sign_negative() {
                    return Some(HALF);
                }
                u64::try_from(parts.whole.checked_rem_euclid(1 << 64)?).ok()
            }
        }
    }

    /// `doubleValue`
    ///
    /// # 契約
    /// - 後: 最も近い値 @test(sake-mac-core foundation::numeral::tests::integers_become_the_nearest_reals)
    #[must_use]
    pub fn double(self) -> Option<f64> {
        match self {
            Self::Signed(value) => value.to_string().parse().ok(),
            Self::Unsigned(value) => value.to_string().parse().ok(),
            Self::Float(value) => Some(f64::from(value)),
            Self::Double(value) => Some(value),
        }
    }

    /// `floatValue`
    ///
    /// # 契約
    /// - 後: 最も近い値 (丸めは一度) @test(sake-mac-core foundation::numeral::tests::integers_become_the_nearest_reals)
    #[must_use]
    pub fn float(self) -> Option<f32> {
        match self {
            Self::Signed(value) => value.to_string().parse().ok(),
            Self::Unsigned(value) => value.to_string().parse().ok(),
            Self::Float(value) => Some(value),
            // (1,100 桁あれば `double` の展開は正確なので、丸めは読むときの一度だけ)
            Self::Double(value) => format!("{value:.1100}").parse().ok(),
        }
    }

    /// `boolValue`
    ///
    /// # 契約
    /// - 後: 0 でなければ真 (`NaN` も) @test(sake-mac-core foundation::numeral::tests::whole_reals_wrap_and_the_rest_is_cut)
    #[must_use]
    pub fn truth(self) -> bool {
        match self {
            Self::Signed(value) => value != 0,
            Self::Unsigned(value) => value != 0,
            Self::Float(value) => value != 0.0,
            Self::Double(value) => value != 0.0,
        }
    }

    /// `-hash`。比べて同じになる数は同じ値 ([`Numeral::order`] と同じく `double` にして、`-0` は 0)。
    ///
    /// # 契約
    /// - 後: 比べて同じ数は同じ値 @test(sake-mac-core foundation::numeral::tests::equal_numbers_hash_alike)
    #[must_use]
    pub fn hash_value(self) -> Option<u64> {
        let value = self.double()?;
        Some(if value == 0.0 { 0 } else { value.to_bits() })
    }

    /// `stringValue`
    ///
    /// # 契約
    /// - 後: 整数は十進、`float` は `%0.7g`、`double` は `%0.16g` @test(sake-mac-core foundation::numeral::tests::strings_are_as_recorded)
    #[must_use]
    pub fn text(self) -> Option<String> {
        match self {
            Self::Signed(value) => Some(value.to_string()),
            Self::Unsigned(value) => Some(value.to_string()),
            Self::Float(value) => general(f64::from(value), 7),
            Self::Double(value) => general(value, 16),
        }
    }

    /// `compare:` と `isEqualToNumber:`。整数どうしは正確に、どちらかが実数なら `double` で比べる。記録の無い `NaN` は `None`。
    ///
    /// # 契約
    /// - 後: 上の通り @test(sake-mac-core foundation::numeral::tests::numbers_are_ordered_as_recorded)
    #[must_use]
    pub fn order(self, other: Self) -> Option<Ordering> {
        let integer = |number| match number {
            Self::Signed(value) => Some(i128::from(value)),
            Self::Unsigned(value) => Some(i128::from(value)),
            Self::Float(_) | Self::Double(_) => None,
        };
        match (integer(self), integer(other)) {
            (Some(left), Some(right)) => Some(left.cmp(&right)),
            (None, _) | (_, None) => self.double()?.partial_cmp(&other.double()?),
        }
    }
}

#[cfg(test)]
mod tests;
