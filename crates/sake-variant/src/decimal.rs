//! DECIMAL (96 ビットまでの整数を 10 の何乗かで割った数) と、十進の丸め。

use sake_cpu::alu::low32;
use sake_cpu::ieee::{self, IntWidth, Mode, Size};
use sake_num::{Absent, AtLeastOne as _, OrAbsent as _};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 桁の数の最大。
pub const PLACES: u32 = 28;
/// 整数が入る値の上限 (2 の 96 乗)。
const LIMIT: u128 = 1 << 96;
/// 負の印。
const NEGATIVE: u32 = 0x80;
/// 2 の 32 乗。
const WORD: f64 = 4_294_967_296.0;
/// 10 の 0 乗から 28 乗までの倍精度の数。
const POWERS: [f64; 29] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16, 1e17, 1e18, 1e19, 1e20, 1e21, 1e22, 1e23, 1e24, 1e25, 1e26, 1e27, 1e28,
];

/// DECIMAL の値。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decimal {
    /// 負か (0 にも付く)。
    pub negative: bool,
    /// 小数点の下の桁の数。
    pub scale: u32,
    /// 小数点を除いた整数。
    pub value: u128,
}

/// 10 の `power` 乗。
#[must_use]
pub const fn ten(power: u32) -> u128 {
    10u128.saturating_pow(power)
}

/// `value` の、下から `shift` ビットの所の 32 ビット。
///
/// # 契約
/// - 後: 128 ビットの上は 0 @kani(oleaut_decimal_words)
///
/// 篩型で絞らない: 128 以上のずらしは 0 (値は Flux の扱う整数より広い)
#[must_use]
pub(crate) const fn word(value: u128, shift: u32) -> u32 {
    let Some(value) = value.checked_shr(shift) else { return 0 };
    let [a, b, c, d, ..] = value.to_le_bytes();
    u32::from_le_bytes([a, b, c, d])
}

/// 割る数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct By(pub u128);

/// `value / by` を、一番近い整数 (真ん中なら偶数) へ丸める。
///
/// # 契約
/// - 拒む: `by` が 0 なら 0
/// - 後: 商との差は半分以下で、ちょうど半分なら偶数 @kani(oleaut_nearest)
///
/// 篩型で絞らない: 値はどの値でも (除算の後の大小で決めるだけ)
#[must_use]
pub const fn nearest(value: u128, By(by): By) -> u128 {
    let (Some(quotient), Some(rest)) = (value.checked_div(by), value.checked_rem(by)) else {
        return 0;
    };
    let other = by.saturating_sub(rest);
    let up = rest > other || (rest == other && !quotient.is_multiple_of(2));
    if up { quotient.saturating_add(1) } else { quotient }
}

/// 倍精度の数の形ごとの、有効な桁の数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Precise {
    /// 単精度の 7 桁。
    Seven,
    /// 倍精度の 15 桁。
    Fifteen,
}

impl Precise {
    /// 一番上の桁の、10 の冪。
    #[flux_rs::spec(fn(Self) -> i32{v: v == 6 || v == 14})]
    const fn top(self) -> i32 {
        match self {
            Precise::Seven => 6,
            Precise::Fifteen => 14,
        }
    }
}

/// 数 `value` に 10 の `power` 乗 (負なら割る) を掛ける。
fn scaled(value: f64, power: i32) -> f64 {
    let by = usize::try_from(power.unsigned_abs()).ok().and_then(|index| POWERS.get(index)).copied().absent(Absent::PastEnd, 1.0);
    if power < 0 { value / by } else { value * by }
}

/// 整数 `value` の終わりの 0 を、Windows と同じ順 (8・4・2・1 桁) に除く。
///
/// # 契約
/// - 後: (残りの整数, 残りの桁の数)。除くのは `scale` と `most` の桁まで。下のビットが 0 でない塊は割り切れないので試さず、試した塊が割り切れなければその幅は終わる @test(sake::guests varnumber::the_default_host_matches_windows)
///
/// 篩型で絞らない: 桁の数は飽和の引き算で減るだけ
fn trimmed(mut value: u128, mut scale: u32, most: u32) -> (u128, u32) {
    let mut left = scale.min(most);
    for width in [8u32, 4, 2, 1] {
        let by = ten(width);
        if left >= width && value.is_multiple_of(by) {
            value = nearest(value, By(by));
            scale = scale.saturating_sub(width);
            left = left.saturating_sub(width);
        }
    }
    (value, scale)
}

impl Decimal {
    /// VARIANT の四語の DECIMAL。
    ///
    /// # 契約
    /// - 拒む: 桁の数が 28 を超えるか、符号が 0 と 0x80 以外なら `None`
    /// - 後: 種類の語の上に桁の数と符号、次の語に上の 32 ビット、下の二語に下と中の 32 ビット @kani(oleaut_decimal_words)
    ///
    /// 篩型で絞らない: 語はどの値でも (欄を読むだけ)
    #[must_use]
    pub fn read(words: [u32; 4]) -> Option<Decimal> {
        let [head, high, low, middle] = words;
        let [_, _, scale, sign] = head.to_le_bytes();
        let (scale, sign) = (u32::from(scale), u32::from(sign));
        if scale > PLACES || (sign != 0 && sign != NEGATIVE) {
            return None;
        }
        Some(Decimal { negative: sign != 0, scale, value: (u128::from(high) << 64) | (u128::from(middle) << 32) | u128::from(low) })
    }

    /// 比べるために読んだ、VARIANT の四語の DECIMAL。
    ///
    /// # 契約
    /// - 拒む: 桁の数が 28 を超えれば `None`
    /// - 後: 符号は印のバイトの一番上のビットだけで決まり、他は [`Decimal::read`] と同じ @kani(oleaut_decimal_words)
    ///
    /// 篩型で絞らない: 語はどの値でも (欄を読むだけ)
    #[must_use]
    pub fn compared([head, high, low, middle]: [u32; 4]) -> Option<Decimal> {
        Decimal::read([head & 0x80FF_FFFF, high, low, middle])
    }

    /// 値の順。
    ///
    /// # 契約
    /// - 後: 桁の数によらず値で比べ、0 は符号が違っても等しい @test(sake::guests varcmp::the_default_host_matches_windows) @test(sake::guests varcmpedge::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    pub fn order(&self, other: &Decimal) -> core::cmp::Ordering {
        let parts = |of: &Decimal| {
            let by = ten(of.scale).at_least_one();
            let rest = (of.value % by).saturating_mul(ten(PLACES.saturating_sub(of.scale)));
            (of.value / by, rest)
        };
        let size = parts(self).cmp(&parts(other));
        match (self.negative && self.value != 0, other.negative && other.value != 0) {
            (false, false) => size,
            (true, true) => size.reverse(),
            (true, false) => core::cmp::Ordering::Less,
            (false, true) => core::cmp::Ordering::Greater,
        }
    }

    /// VARIANT の四語。下の 16 ビットは種類 `kind`。
    ///
    /// # 契約
    /// - 後: [`Decimal::read`] の逆 @kani(oleaut_decimal_words)
    ///
    /// 篩型で絞らない: 種類はどの値でも (欄へ置くだけ)
    #[must_use]
    pub fn words(self, kind: u16) -> [u32; 4] {
        let sign = if self.negative { NEGATIVE } else { 0 };
        [u32::from(kind) | ((self.scale & 0xFF) << 16) | (sign << 24), word(self.value, 64), word(self.value, 0), word(self.value, 32)]
    }

    /// 小数点の下 `scale` 桁の整数 `value` の DECIMAL。
    ///
    /// # 契約
    /// - 拒む: 96 ビットに入らなければ `None`
    /// - 後: その値 @kani(oleaut_decimal_words)
    ///
    /// 篩型で絞らない: 値の幅は比べて決める
    #[must_use]
    pub fn of(negative: bool, scale: u32, value: u128) -> Option<Decimal> {
        (value < LIMIT).then_some(Decimal { negative, scale, value })
    }

    /// 大きさに 10 の `places` 乗を掛けて、一番近い整数 (真ん中なら偶数) へ丸める。`places` は 4 まで。
    ///
    /// # 契約
    /// - 後: 丸めた大きさ (符号は見ない) @test(sake::guests vardec::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 冪は飽和するだけ
    #[must_use]
    pub const fn rounded(self, places: u32) -> u128 {
        if self.scale >= places {
            nearest(self.value, By(ten(self.scale.saturating_sub(places))))
        } else {
            self.value.saturating_mul(ten(places.saturating_sub(self.scale)))
        }
    }

    /// 倍精度の数。
    ///
    /// # 契約
    /// - 後: 上の 32 ビットと下の 64 ビットを足してから 10 の冪で一度割った値 @test(sake::guests vardec::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    pub fn real(self) -> f64 {
        let part = |shift: u32| f64::from(word(self.value, shift));
        let whole = part(64) * WORD * WORD + (part(32) * WORD + part(0));
        let size = scaled(whole, 0i32.saturating_sub_unsigned(self.scale));
        if self.negative { -size } else { size }
    }

    /// 倍精度の数 `value` を、有効な桁の数 `precise` の DECIMAL にする。
    ///
    /// # 契約
    /// - 拒む: 96 ビットに入らない数と、有限でない数は `None`
    /// - 後: 桁の数を指数から見積もり、足りなければ一桁増やして整数へ丸め、終わりの 0 を除く。小さすぎる数は符号の無い 0 @test(sake::guests varnumber::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数は篩型に載らない (指数の計算は飽和)
    #[must_use]
    pub fn from_real(value: f64, precise: Precise) -> Option<Decimal> {
        const ZERO: Decimal = Decimal { negative: false, scale: 0, value: 0 };
        let field = low32((value.to_bits() >> 52) & 0x7FF).cast_signed();
        let exponent = field.saturating_sub(1022);
        if exponent < -94 {
            return Some(ZERO);
        }
        if exponent > 96 {
            return None;
        }
        let top = precise.top();
        let over = scaled(1.0, top.saturating_add(1));
        // 指数に log10(2) (2 の 16 乗倍) を掛けて、小数点の下に取る桁の数を見積もる。
        let mut power = top.saturating_sub(exponent.saturating_mul(19728) >> 16).min(28);
        let size = value.abs();
        let mut digits = if power == -1 && size < over { power = 0; size } else { scaled(size, power) };
        if digits < scaled(1.0, top) && power < 28 {
            digits *= 10.0;
            power = power.saturating_add(1);
        }
        let (whole, _) = ieee::to_int(Size::Double, digits.to_bits(), Mode::NEAREST, false, IntWidth::Qword);
        if whole == 0 {
            return Some(ZERO);
        }
        let negative = value.is_sign_negative();
        let whole = u128::from(whole);
        match u32::try_from(power) {
            Ok(scale) => {
                let (value, scale) = trimmed(whole, scale, top.unsigned_abs());
                Decimal::of(negative, scale, value)
            }
            Err(_) => Decimal::of(negative, 0, whole.saturating_mul(ten(power.unsigned_abs()))),
        }
    }
}
