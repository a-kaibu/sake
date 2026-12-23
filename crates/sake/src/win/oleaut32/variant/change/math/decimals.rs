//! DECIMAL の和・差・積・商。
//!
//! 全て Windows 実機 (guest/varadd.golden・varsub.golden・varmul.golden・vardiv.golden・vardecs.golden) で測った。
//! - 和と積は正確な答えを、96 ビットと小数点の下 28 桁に入るまで桁を減らし、一度だけ一番近い値 (真ん中なら偶数) へ丸める。
//! - 商は、割り切れるまで [`reach`] の桁ずつ増やし、増やせなければ余りから丸める。割り切れなかった商だけ、終わりの 0 を除く。

use super::super::decimal::{Decimal, PLACES, nearest, ten, word};
use super::super::Refused;

#[cfg(kani)]
mod proofs;

/// 値が入る上限 (2 の 96 乗)。
const LIMIT: u128 = 1 << 96;

/// 192 ビットの整数。上の語から並べるので、並びの大小が値の大小になる。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Wide([u32; 6]);

impl Wide {
    /// `value` の値。
    ///
    /// # 契約
    /// - 後: 同じ値 @kani(oleaut_wide_steps)
    ///
    /// 篩型で絞らない: 値はどの値でも (語に分けるだけ)
    #[flux_rs::spec(fn(u128) -> Wide)]
    const fn of(value: u128) -> Wide {
        Wide([0, 0, word(value, 96), word(value, 64), word(value, 32), word(value, 0)])
    }

    /// `self * by + plus`。
    ///
    /// # 契約
    /// - 後: 192 ビットを超えた分は捨てる @kani(oleaut_wide_steps)
    ///
    /// 篩型で絞らない: 値はどの値でも (語の積と和は 64 ビットに入る)
    #[flux_rs::spec(fn(Self, u32, u32) -> Wide)]
    fn times(self, by: u32, plus: u32) -> Wide {
        let mut carry = u64::from(plus);
        let mut out = self;
        for part in out.0.iter_mut().rev() {
            let sum = u64::from(*part).wrapping_mul(u64::from(by)).wrapping_add(carry);
            *part = sake_cpu::alu::low32(sum);
            carry = sum >> 32;
        }
        out
    }

    /// `self + other`。
    ///
    /// # 契約
    /// - 後: 192 ビットを超えた分は捨てる @kani(oleaut_wide_sums)
    ///
    /// 篩型で絞らない: 値はどの値でも (語の和は 64 ビットに入る)
    #[flux_rs::spec(fn(Self, Wide) -> Wide)]
    fn plus(self, other: Wide) -> Wide {
        let mut carry = 0;
        let mut out = self;
        for (part, more) in out.0.iter_mut().zip(other.0).rev() {
            let sum = u64::from(*part).wrapping_add(u64::from(more)).wrapping_add(carry);
            *part = sake_cpu::alu::low32(sum);
            carry = sum >> 32;
        }
        out
    }

    /// `self - other`。
    ///
    /// # 契約
    /// - 後: 0 より小さい答えは 2 の 192 乗で回る。[`Wide::plus`] の逆 @kani(oleaut_wide_sums)
    ///
    /// 篩型で絞らない: 値はどの値でも (ビットを返して足すだけ)
    #[flux_rs::spec(fn(Self, Wide) -> Wide)]
    fn minus(self, other: Wide) -> Wide {
        self.plus(Wide(other.0.map(|part| !part))).plus(Wide::of(1))
    }

    /// 10 で割った (商, 余り)。
    ///
    /// # 契約
    /// - 後: 商に [`Wide::times`] で 10 を掛けて余りを足せば元の値。余りは 10 より小さい @kani(oleaut_wide_steps)
    ///
    /// 篩型で絞らない: 値はどの値でも (上の語から一語ずつ割る)
    #[flux_rs::spec(fn(Self) -> (Wide, u32))]
    fn tenth(self) -> (Wide, u32) {
        let mut rest = 0u64;
        let mut out = self;
        for part in &mut out.0 {
            let value = rest << 32 | u64::from(*part);
            *part = sake_cpu::alu::low32(value.checked_div(10).unwrap_or(0));
            rest = value.checked_rem(10).unwrap_or(0);
        }
        (out, sake_cpu::alu::low32(rest))
    }

    /// DECIMAL に入る大きさなら、その値。
    ///
    /// # 契約
    /// - 拒む: 96 ビットに入らなければ `None`
    /// - 後: 同じ値 @kani(oleaut_wide_steps)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Self) -> Option<u128>)]
    fn small(self) -> Option<u128> {
        let [a, b, c, high, middle, low] = self.0;
        (a | b | c == 0).then_some(u128::from(high) << 64 | u128::from(middle) << 32 | u128::from(low))
    }
}

/// 小数点の下 `scale` 桁の大きさ `value` を、DECIMAL に入るまで桁を減らして丸める。
///
/// # 契約
/// - 拒む: 小数点の上だけで 96 ビットを超えれば DISP_E_OVERFLOW
/// - 後: 捨てた桁の全てを見て一度だけ丸める (真ん中なら偶数) @kani(oleaut_decimal_fits) @test(sake::guests vardecs::the_default_host_matches_windows)
///
/// 篩型で絞らない: 桁の数は一つずつ減るだけ
#[flux_rs::spec(fn(bool, u32, Wide) -> Result<Decimal, Refused>)]
fn fit(negative: bool, mut scale: u32, mut value: Wide) -> Result<Decimal, Refused> {
    // 最後に捨てた桁と、その前に捨てた桁に 0 でないものがあるか。
    let mut dropped = 0;
    let mut below = false;
    loop {
        if scale <= PLACES && let Some(kept) = value.small() {
            let up = dropped > 5 || (dropped == 5 && (below || !kept.is_multiple_of(2)));
            let rounded = if up { kept.saturating_add(1) } else { kept };
            if let Some(made) = Decimal::of(negative, scale, rounded) {
                return Ok(made);
            }
        }
        scale = scale.checked_sub(1).ok_or(Refused::Overflow)?;
        below |= dropped != 0;
        (value, dropped) = value.tenth();
    }
}

/// `left + right`。
///
/// # 契約
/// - 拒む: 96 ビットに入らなければ DISP_E_OVERFLOW
/// - 後: 小数点の下は多い方の桁の数。差が 0 なら、桁の数の少ない方 (同じなら `right`、9 桁を超えて違う 0 どうしなら多い方) の符号 @test(sake::guests varadd::the_default_host_matches_windows) @test(sake::guests vardecs::the_default_host_matches_windows)
///
/// 篩型で絞らない: 桁の数の差は飽和の引き算
#[flux_rs::spec(fn(Decimal, Decimal) -> Result<Decimal, Refused>)]
pub(super) fn sum(left: Decimal, right: Decimal) -> Result<Decimal, Refused> {
    let scale = left.scale.max(right.scale);
    let aligned = |of: Decimal| (of.scale..scale).fold(Wide::of(of.value), |value, _| value.times(10, 0));
    let (first, second) = (aligned(left), aligned(right));
    if left.negative == right.negative {
        return fit(left.negative, scale, first.plus(second));
    }
    // 打ち消し合えば桁の数の少ない方の符号。ただし 9 桁を超えて違う 0 どうしなら、多い方の符号。
    let far = left.value == 0 && left.scale.abs_diff(right.scale) > 9;
    let other = if far { left.scale > right.scale } else { left.scale < right.scale };
    if first > second || (first == second && other) {
        return fit(left.negative, scale, first.minus(second));
    }
    fit(right.negative, scale, second.minus(first))
}

/// `left - right`。
///
/// # 契約
/// - 拒む: [`sum`] の拒むもの
/// - 後: 符号を返した `right` との [`sum`] @test(sake::guests varsub::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(Decimal, Decimal) -> Result<Decimal, Refused>)]
pub(super) fn difference(left: Decimal, right: Decimal) -> Result<Decimal, Refused> {
    sum(left, Decimal { negative: !right.negative, ..right })
}

/// 積と商が使う、符号も桁も無い 0。
pub(super) const ZERO: Decimal = Decimal { negative: false, scale: 0, value: 0 };

/// `left * right`。
///
/// # 契約
/// - 拒む: 96 ビットに入らなければ DISP_E_OVERFLOW
/// - 後: 0 は、両方が 32 ビットに入れば桁の数と符号を持ち、他は [`ZERO`]。両方が 32 ビットに入って桁の数の和が 47 を超えても [`ZERO`] @test(sake::guests varmul::the_default_host_matches_windows) @test(sake::guests vardecs::the_default_host_matches_windows)
///
/// 篩型で絞らない: 桁の数の和は飽和の足し算
#[flux_rs::spec(fn(Decimal, Decimal) -> Result<Decimal, Refused>)]
pub(super) fn product(left: Decimal, right: Decimal) -> Result<Decimal, Refused> {
    /// 32 ビットの積で、丸めて 0 でないことのある桁の数の和の最大。
    const MOST: u32 = PLACES + 19;
    let scale = left.scale.saturating_add(right.scale);
    let narrow = u32::try_from(left.value).is_ok() && u32::try_from(right.value).is_ok();
    if if narrow { scale > MOST } else { left.value == 0 || right.value == 0 } {
        return Ok(ZERO);
    }
    let rows = [64, 32, 0].map(|shift| Wide::of(left.value).times(word(right.value, shift), 0));
    let value = rows.into_iter().fold(Wide::of(0), |value, row| value.times(1 << 16, 0).times(1 << 16, 0).plus(row));
    fit(left.negative != right.negative, scale, value)
}

/// 余りの在る商 `value` に、一度に増やす桁の数。小数点の下は今 `scale` 桁。
///
/// # 契約
/// - 後: 9 桁までで、小数点の下が 28 桁を超えない最大。10 の冪を掛けて 96 ビットに入る最大の値と、上の 64 ビットだけを比べて小さいもの。無ければ 0 @kani(oleaut_quotient_reach) @test(sake::guests vardecs::the_default_host_matches_windows)
///
/// 篩型で絞らない: 桁の数は比べるだけ
#[flux_rs::spec(fn(u128, i32) -> u32)]
fn reach(value: u128, scale: i32) -> u32 {
    let room = PLACES.cast_signed().saturating_sub(scale);
    (1..=9u32)
        .rev()
        .find(|more| more.cast_signed() <= room && value >> 32 < LIMIT.saturating_sub(1).checked_div(ten(*more)).unwrap_or(0) >> 32)
        .unwrap_or(0)
}

/// `left / right`。`right` は 0 でない。
///
/// # 契約
/// - 拒む: 96 ビットに入らなければ DISP_E_OVERFLOW
/// - 後: 規則はこのファイルの先頭。初めの桁の数は `left` と `right` の差 @test(sake::guests vardiv::the_default_host_matches_windows) @test(sake::guests vardecs::the_default_host_matches_windows)
///
/// 篩型で絞らない: 除算は 0 を確かめるもので、桁の数は飽和の計算
#[flux_rs::spec(fn(Decimal, Decimal) -> Result<Decimal, Refused>)]
pub(super) fn quotient(left: Decimal, right: Decimal) -> Result<Decimal, Refused> {
    let by = right.value;
    let divided = |value: u128| (value.checked_div(by).unwrap_or(0), value.checked_rem(by).unwrap_or(0));
    let negative = left.negative != right.negative;
    let mut scale = left.scale.cast_signed().saturating_sub(right.scale.cast_signed());
    let (mut value, mut rest) = divided(left.value);
    let exact = rest == 0;
    while rest != 0 || scale < 0 {
        let more = if rest == 0 { scale.unsigned_abs().min(9) } else { reach(value, scale) };
        if more == 0 {
            break;
        }
        scale = scale.saturating_add_unsigned(more);
        let (digits, left_over) = divided(rest.saturating_mul(ten(more)));
        value = value.saturating_mul(ten(more)).saturating_add(digits);
        rest = left_over;
        if value >= LIMIT {
            break;
        }
    }
    let places = u32::try_from(scale).map_err(|_| Refused::Overflow)?;
    if value >= LIMIT {
        // 増やした桁の和で 96 ビットを超えた。一桁戻して、捨てた桁と余りから丸める。
        let places = places.checked_sub(1).ok_or(Refused::Overflow)?;
        let (kept, digit) = Wide::of(value).tenth();
        let kept = kept.small().ok_or(Refused::Overflow)?;
        let up = digit > 5 || (digit == 5 && (rest != 0 || !kept.is_multiple_of(2)));
        return shortened(negative, places, if up { kept.saturating_add(1) } else { kept });
    }
    if exact {
        return Decimal::of(negative, places, value).ok_or(Refused::Overflow);
    }
    let half = by.saturating_sub(rest);
    let up = rest > half || (rest == half && !value.is_multiple_of(2));
    if up && value == LIMIT.saturating_sub(1) {
        // 一番大きい値の切り上げは、2 の 96 乗を 10 で割って丸めた値。
        let places = places.checked_sub(1).ok_or(Refused::Overflow)?;
        return shortened(negative, places, nearest(LIMIT, 10));
    }
    shortened(negative, places, if up { value.saturating_add(1) } else { value })
}

/// 小数点の下 `scale` 桁の `value` の、終わりの 0 を除いた DECIMAL。
///
/// # 契約
/// - 拒む: 96 ビットに入らなければ DISP_E_OVERFLOW
/// - 後: [`stripped`] の値 @test(sake::guests vardecs::the_default_host_matches_windows)
///
/// 篩型で絞らない: 桁の数は減るだけ
#[flux_rs::spec(fn(bool, u32, u128) -> Result<Decimal, Refused>)]
fn shortened(negative: bool, scale: u32, value: u128) -> Result<Decimal, Refused> {
    let (value, scale) = stripped(value, scale);
    Decimal::of(negative, scale, value).ok_or(Refused::Overflow)
}

/// 小数点の下の終わりの 0 を全て除いた (大きさ, 桁の数)。
///
/// # 契約
/// - 後: 値は変わらず、桁の数が 0 か、終わりの桁が 0 でない @kani(oleaut_decimal_strips)
///
/// 篩型で絞らない: 桁の数は一つずつ減るだけ
#[flux_rs::spec(fn(u128, u32) -> (u128, u32))]
fn stripped(mut value: u128, mut scale: u32) -> (u128, u32) {
    while scale > 0 && value.is_multiple_of(10) {
        value = value.checked_div(10).unwrap_or(0);
        scale = scale.saturating_sub(1);
    }
    (value, scale)
}
