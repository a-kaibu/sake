//! 10 進の文字の並びと丸め。

use super::*;

/// 桁の並びの読み方の途中。
#[derive(Clone, Debug, Default)]
pub(super) struct Digits {
    /// 桁。
    pub(super) digits: Vec<u8>,
    /// 点を読んだか。
    pub(super) point: bool,
    /// 点の後の桁の数。
    pub(super) after: i32,
    /// 一つでも桁を読んだか。
    pub(super) any: bool,
}

/// 十進の数。
///
/// # 契約
/// - 拒む: 書き方の誤りは `Mismatch`、測っていない大きさの指数と通貨の記号は `Unmeasured` @test(names_are_read_as_windows)
/// - 後: 書かれた値 @test(names_are_read_as_windows)
pub(super) fn decimal(text: &[u16]) -> Result<Decimal, Miss> {
    // ドルと円の記号。どれが通貨の記号かは、地域の設定で変わる。
    if text.iter().any(|unit| matches!(unit, 0x24 | 0xa5 | 0xffe5)) {
        return Err(Miss::Unmeasured);
    }
    let (mark, rest) = match text.split_first() {
        Some((&mark @ (0x28 | 0x2b | 0x2d), rest)) => (Some(mark), trimmed(rest)),
        _ => (None, text),
    };
    let mut read = Digits::default();
    let mut rest = rest;
    while let Some((&unit, next)) = rest.split_first() {
        match unit {
            0x30..=0x39 => {
                read.any = true;
                if unit != 0x30 || !read.digits.is_empty() {
                    let [digit, _] = unit.wrapping_sub(0x30).to_le_bytes();
                    read.digits.push(digit);
                }
                if read.point {
                    read.after = read.after.saturating_add(1);
                }
            }
            0x2e if !read.point => read.point = true,
            0x2c if read.any => {}
            _ => break,
        }
        rest = next;
    }
    if !read.any {
        return Err(Miss::Mismatch);
    }
    let (exponent, rest) = exponent(rest)?;
    let negative = tail(mark, trimmed(rest))?;
    Ok(Decimal { negative, digits: read.digits, power: exponent.saturating_sub(read.after) })
}

/// 指数と、その後。
///
/// # 契約
/// - 拒む: 桁が無いか、32 ビットに収まらなければ `Mismatch`。[`MOST`] を超えれば `Unmeasured` @test(names_are_read_as_windows)
/// - 後: 指数。`e` も `d` も無ければ 0 @test(names_are_read_as_windows)
pub(super) fn exponent(text: &[u16]) -> Result<(i32, &[u16]), Miss> {
    let Some((&(0x44 | 0x45 | 0x64 | 0x65), rest)) = text.split_first() else { return Ok((0, text)) };
    let (negative, mut rest) = match rest.split_first() {
        Some((&0x2d, rest)) => (true, rest),
        Some((&0x2b, rest)) => (false, rest),
        _ => (false, rest),
    };
    let mut value = None;
    while let Some((&unit @ 0x30..=0x39, next)) = rest.split_first() {
        value = Some(value.absent(Absent::Unset, 0_i32).saturating_mul(10).saturating_add(i32::from(unit.wrapping_sub(0x30))));
        rest = next;
    }
    match value {
        None | Some(i32::MAX) => Err(Miss::Mismatch),
        Some(value) if value > MOST => Err(Miss::Unmeasured),
        Some(value) => Ok((if negative { value.saturating_neg() } else { value }, rest)),
    }
}

/// 数の後の、括弧の終わりか後ろに付けた符号。
///
/// # 契約
/// - 拒む: ほかの文字が残れば `Mismatch` @test(names_are_read_as_windows)
/// - 後: 負の数か @test(names_are_read_as_windows)
pub(super) const fn tail(mark: Option<u16>, rest: &[u16]) -> Result<bool, Miss> {
    match (mark, rest) {
        (Some(0x28), [0x29]) | (Some(0x2d), []) | (None, [0x2d]) => Ok(true),
        (Some(0x2b) | None, []) | (None, [0x2b]) => Ok(false),
        _ => Err(Miss::Mismatch),
    }
}

/// 整数への丸めの結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Rounded {
    /// 整数。
    pub(super) whole: i128,
    /// 0 から遠い方へ丸めたか。
    pub(super) up: bool,
}

/// 十進の数。値は `digits` の並ぶ整数に 10 の `power` 乗を掛けたもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Decimal {
    /// 負の符号が付いていたか。
    pub(super) negative: bool,
    /// 頭の 0 を除いた桁 (0 から 9)。0 なら空。
    pub(super) digits: Vec<u8>,
    /// 10 の冪。
    pub(super) power: i32,
}

impl Decimal {
    /// 整数に丸める。半分は偶数へ。
    ///
    /// # 契約
    /// - 拒む: 点の前の桁が `most` を超えれば `None` (0 でも) @test(names_are_read_as_windows)
    /// - 後: 一番近い整数。32 ビットを超える数は、超えたままの大きい数 @test(names_are_read_as_windows)
    pub(super) fn rounded(&self, most: i32) -> Option<Rounded> {
        let count = i32::try_from(self.digits.len().max(1)).ok()?;
        let before = count.saturating_add(self.power);
        if before > most {
            return None;
        }
        // 点の前の桁と、点の後の初めの桁と、その後に 0 でない桁があるか。
        let mut whole = 0_i128;
        let mut half = 0_u8;
        let mut more = false;
        let mut at = before;
        for &digit in &self.digits {
            match at {
                1.. => whole = whole.saturating_mul(10).saturating_add(i128::from(digit)),
                0 => half = digit,
                ..0 => more |= digit != 0,
            }
            at = at.saturating_sub(1);
        }
        while at > 0 {
            whole = whole.saturating_mul(10);
            at = at.saturating_sub(1);
        }
        let up = half > 5 || (half == 5 && (more || whole % 2 == 1));
        let whole = if up { whole.saturating_add(1) } else { whole };
        Some(Rounded { whole: if self.negative { whole.saturating_neg() } else { whole }, up })
    }

    /// 倍精度の数。
    ///
    /// # 契約
    /// - 拒む: 大きすぎれば `None` @test(names_are_read_as_windows)
    /// - 後: [`EXACT`] 桁に丸めた数に一番近い数 @test(names_are_read_as_windows)
    pub(super) fn double(&self) -> Option<f64> {
        let mut text = String::new();
        text.push(if self.negative { '-' } else { '+' });
        let mut whole = 0_u128;
        for &digit in self.digits.iter().take(EXACT) {
            whole = whole.saturating_mul(10).saturating_add(u128::from(digit));
        }
        if self.digits.get(EXACT).is_some_and(|&digit| digit >= 5) {
            whole = whole.saturating_add(1);
        }
        text.push_str(&whole.to_string());
        let mut power = self.power;
        for _ in self.digits.iter().skip(EXACT) {
            power = power.saturating_add(1);
        }
        text.push('e');
        text.push_str(&power.to_string());
        text.parse::<f64>().ok().filter(|value| value.is_finite())
    }
}

/// 倍精度の数にする。
///
/// # 契約
/// - 拒む: 大きすぎる数は `Range`、30 桁からのビットの並びは `Mismatch`、測っていない長さ (21 から 29 桁) は `Unmeasured` @test(names_are_read_as_windows)
/// - 後: 一番近い数。番号に収まらないビットの並びは、どれも番号に収まらない大きい数 @test(names_are_read_as_windows)
pub(super) fn floated(written: &Written) -> Result<f64, Miss> {
    match written {
        Written::Decimal(value) => value.double().ok_or(Miss::Range),
        Written::Bits(_, 30..) => Err(Miss::Mismatch),
        Written::Bits(_, 21..) => Err(Miss::Unmeasured),
        Written::Bits(value, _) if u64::try_from(*value).is_err() => Err(Miss::Range),
        Written::Bits(value, _) => {
            let [a, b, c, d, ..] = value.min(&0xffff_ffff).to_le_bytes();
            Ok(f64::from(u32::from_le_bytes([a, b, c, d])))
        }
    }
}

/// 単精度に丸めた数。
///
/// # 契約
/// - 拒む: 単精度に収まらなければ `Range` @test(names_are_read_as_windows)
/// - 後: 一番近い単精度の数。1e-9 より小さい数と 65536 からの数は、番号に丸めた答えが変わらないのでそのまま @test(names_are_read_as_windows)
pub(super) fn singled(value: f64) -> Result<f64, Miss> {
    let size = value.abs();
    if size >= SINGLE {
        return Err(Miss::Range);
    }
    // 番号になるのは 65536 より小さい数だけなので、丸めはその範囲だけに効く。小さすぎる数は番号 0 になる。
    Ok(if (1e-9..65536.0).contains(&size) { f64::from(crate::linear::narrow(size)).copysign(value) } else { value })
}

/// 小数を番号に丸める。半分は偶数へ。
///
/// # 契約
/// - 拒む: 16 ビットに収まらなければ `None` @test(names_are_read_as_windows)
/// - 後: 番号 @test(names_are_read_as_windows)
pub(super) fn numbered(value: f64) -> Option<u16> {
    let near = value.round_ties_even();
    (0..=u16::MAX).find(|&number| f64::from(number) == near)
}
