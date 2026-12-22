//! 128 ビットの値の浮動小数点の演算の値。丸めは最も近い値 (偶数への丸め)、非正規化数はそのまま計算する (Wasm の SIMD と同じ)。
//!
//! 計算 (和・積・平方根・整数への丸め・大きさの変換) の結果が NaN なら、そのビットは CPU の種類でも Wasm の実行器でも違う。
//! ここでは正の静かな NaN ([`NAN32`]・[`NAN64`]) とするが、持ち上げる側は、結果が NaN になりうる計算の後に必ず
//! [`Leave`](crate::x64::Effect::Leave) を置き、NaN のビットを誰にも見せない ([`crate::exact`])。

use core::cmp::Ordering;

use sake_cpu::ieee::{self, IntWidth, Mode, Size};
use sake_cpu::inst::sse::Lane;
use sake_cpu::sse::lanes::{lane, signed, width};

use super::ops::{Sign, build};

/// 計算の結果の NaN (単精度)。
pub const NAN32: u64 = 0x7FC0_0000;
/// 計算の結果の NaN (倍精度)。
pub const NAN64: u64 = 0x7FF8_0000_0000_0000;

listed! {
/// 二つの値の順序の問い。どちらかが NaN なら、[`Order::NotEqual`] だけが成り立つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Order {
    /// 等しい。
    Equal,
    /// 等しくないか、順序が無い。
    NotEqual,
    /// 小さい。
    Less,
    /// 小さいか等しい。
    LessEqual,
}
}

listed! {
/// 整数への丸めの向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Toward {
    /// 最も近い整数 (同じ近さなら偶数)。
    Nearest,
    /// 0 の方。
    Zero,
    /// 小さい方。
    Down,
    /// 大きい方。
    Up,
}
}

/// 欄ごとの二項演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FloatBin {
    /// 和。
    Add,
    /// 差。
    Sub,
    /// 積。
    Mul,
    /// 商。
    Div,
    /// `b < a` なら `b`、他 (NaN と 0 どうしを含む) は `a`。
    Least,
    /// `a < b` なら `b`、他 (NaN と 0 どうしを含む) は `a`。
    Most,
    /// 成り立てば全てのビットが 1、他は 0。
    Compare(Order),
}

/// 欄ごとの単項演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FloatUn {
    /// 絶対値 (符号のビットを 0 にする。NaN も)。
    Abs,
    /// 符号のビットを反す (NaN も)。
    Neg,
    /// 平方根。
    Sqrt,
    /// 整数の値への丸め。
    Round(Toward),
}

/// 欄の種類の変換。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Change {
    /// 下の二つの単精度を、二つの倍精度へ。
    Promote,
    /// 二つの倍精度を、下の二つの単精度へ (上は 0)。
    Demote,
    /// 32 ビットの整数を、大きさの浮動小数点へ (倍精度は下の二つ)。
    FromInts(Sign, Size),
    /// 大きさの浮動小数点を 0 の方へ丸めた 32 ビットの整数へ (倍精度は下の二つで、上は 0)。範囲の外は近い方の端、NaN は 0。
    ToInts(Sign, Size),
}

/// 両方の大きさ。
pub(super) const SIZES: [Size; 2] = [Size::Single, Size::Double];

/// 欄の幅。
///
/// # 契約
/// - 後: 単精度なら 32 ビット、倍精度なら 64 ビットの欄 @test(vector_nodes_mean_what_the_lane_functions_compute)
#[must_use]
pub const fn lane_of(size: Size) -> Lane {
    width(size).1
}

/// 形式の、符号の位置・仮数部のビットの数・指数の偏り。
struct Layout {
    sign: u32,
    fraction: u32,
    bias: u32,
}

/// # 契約
/// - 後: 大きさ `size` の形式
const fn layout(size: Size) -> Layout {
    match size {
        Size::Single => Layout { sign: 31, fraction: 23, bias: 127 },
        Size::Double => Layout { sign: 63, fraction: 52, bias: 1023 },
    }
}

/// `x` の符号のビット。
///
/// # 契約
/// - 後: 符号のビットだけを残した値
///
/// 篩型で絞らない: ビットの並びはどの値でも
#[flux_rs::spec(fn(Size, u64) -> u64)]
const fn sign_of(size: Size, x: u64) -> u64 {
    x & 1u64.wrapping_shl(layout(size).sign)
}

/// NaN か。
///
/// # 契約
/// - 後: 自分との順序が無ければ真
///
/// 篩型で絞らない: ビットの並びはどの値でも
#[flux_rs::spec(fn(Size, u64) -> bool)]
fn is_nan(size: Size, x: u64) -> bool {
    order(size, x, x).is_none()
}

/// 二つの値の順序。
///
/// # 契約
/// - 拒む: どちらかが NaN なら `None`
/// - 後: 二つの値の順序 (+0 と -0 は等しい)
///
/// 篩型で絞らない: ビットの並びはどの値でも
#[flux_rs::spec(fn(Size, u64, u64) -> Option<Ordering>)]
fn order(size: Size, a: u64, b: u64) -> Option<Ordering> {
    ieee::compare(size, a, b, false, false).0
}

/// 計算の結果 `bits`。NaN なら、決まった NaN。
///
/// # 契約
/// - 後: NaN なら [`NAN32`] か [`NAN64`]、他は `bits`
///
/// 篩型で絞らない: ビットの並びはどの値でも
#[flux_rs::spec(fn(Size, u64) -> u64)]
fn settled(size: Size, bits: u64) -> u64 {
    match (is_nan(size, bits), size) {
        (true, Size::Single) => NAN32,
        (true, Size::Double) => NAN64,
        (false, _) => bits,
    }
}

/// 指数の欄。
///
/// # 契約
/// - 後: 符号を除いたビット `magnitude` の、仮数の欄より上 (16 ビットに収まる)
///
/// 篩型で絞らない: ビットの並びはどの値でも
#[flux_rs::spec(fn(Size, u64) -> u32)]
fn exponent_of(size: Size, magnitude: u64) -> u32 {
    let [low, high, ..] = magnitude.wrapping_shr(layout(size).fraction).to_le_bytes();
    u32::from(u16::from_le_bytes([low, high]))
}

/// 整数の値への丸め。
///
/// # 契約
/// - 後: `toward` の向きに丸めた、符号を保つ整数の値 (無限大はそのまま、NaN は決まった NaN)
///
/// 篩型で絞らない: ビットの並びはどの値でも
#[flux_rs::spec(fn(Size, Toward, u64) -> u64)]
fn rounded(size: Size, toward: Toward, x: u64) -> u64 {
    if is_nan(size, x) {
        return settled(size, x);
    }
    let Layout { fraction, bias, .. } = layout(size);
    let sign = sign_of(size, x);
    let magnitude = x ^ sign;
    let exponent = exponent_of(size, magnitude);
    let whole = bias.saturating_add(fraction);
    if exponent >= whole || magnitude == 0 {
        return x;
    }
    let outward = match toward {
        Toward::Nearest | Toward::Zero => false,
        Toward::Down => sign != 0,
        Toward::Up => sign == 0,
    };
    let one = u64::from(bias).wrapping_shl(fraction);
    if exponent < bias {
        // 絶対値が 1 より小さい: 0 か 1。ちょうど 0.5 は偶数の 0。
        let half = one.wrapping_sub(1u64.wrapping_shl(fraction));
        let up = outward || (toward == Toward::Nearest && magnitude > half);
        return if up { sign | one } else { sign };
    }
    let unit = 1u64.wrapping_shl(whole.saturating_sub(exponent));
    let below = magnitude & unit.wrapping_sub(1);
    let kept = magnitude ^ below;
    let half = unit >> 1;
    let up = match toward {
        Toward::Nearest => below > half || (below == half && kept & unit != 0),
        Toward::Zero | Toward::Down | Toward::Up => outward && below != 0,
    };
    sign | if up { kept.wrapping_add(unit) } else { kept }
}

impl Order {
    /// 順序が成り立つか。
    ///
    /// # 契約
    /// - 後: `a` と `b` の間で問いが成り立てば真 @test(vector_nodes_mean_what_the_lane_functions_compute)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[must_use]
    #[flux_rs::spec(fn(Self, Size, u64, u64) -> bool)]
    pub fn holds(self, size: Size, a: u64, b: u64) -> bool {
        let order = order(size, a, b);
        match self {
            Order::Equal => order == Some(Ordering::Equal),
            Order::NotEqual => order != Some(Ordering::Equal),
            Order::Less => order == Some(Ordering::Less),
            Order::LessEqual => matches!(order, Some(Ordering::Less | Ordering::Equal)),
        }
    }
}

impl FloatBin {
    /// 全ての演算。
    ///
    /// # 契約
    /// - 後: 全ての演算を一度ずつ
    pub(super) fn every() -> impl Iterator<Item = FloatBin> {
        [FloatBin::Add, FloatBin::Sub, FloatBin::Mul, FloatBin::Div, FloatBin::Least, FloatBin::Most].into_iter().chain(Order::ALL.map(FloatBin::Compare))
    }

    /// 一つの欄の値。
    ///
    /// # 契約
    /// - 後: 演算の値 (参照実行器の計算と同じ丸め。計算の結果の NaN は決まった NaN)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn(Self, Size, u64, u64) -> u64)]
    pub(super) fn apply(self, size: Size, a: u64, b: u64) -> u64 {
        let mode = Mode::NEAREST;
        match self {
            FloatBin::Add => settled(size, ieee::add(size, a, b, false, mode).bits),
            FloatBin::Sub => settled(size, ieee::add(size, a, b, true, mode).bits),
            FloatBin::Mul => settled(size, ieee::mul(size, a, b, mode).bits),
            FloatBin::Div => settled(size, ieee::div(size, a, b, mode).bits),
            FloatBin::Least => if Order::Less.holds(size, b, a) { b } else { a },
            FloatBin::Most => if Order::Less.holds(size, a, b) { b } else { a },
            FloatBin::Compare(order) => if order.holds(size, a, b) { u64::MAX } else { 0 },
        }
    }
}

impl FloatUn {
    /// 全ての演算。
    ///
    /// # 契約
    /// - 後: 全ての演算を一度ずつ
    pub(super) fn every() -> impl Iterator<Item = FloatUn> {
        [FloatUn::Abs, FloatUn::Neg, FloatUn::Sqrt].into_iter().chain(Toward::ALL.map(FloatUn::Round))
    }

    /// 一つの欄の値。
    ///
    /// # 契約
    /// - 後: 演算の値 (計算の結果の NaN は決まった NaN)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn(Self, Size, u64) -> u64)]
    pub(super) fn apply(self, size: Size, a: u64) -> u64 {
        match self {
            FloatUn::Abs => a ^ sign_of(size, a),
            FloatUn::Neg => a ^ 1u64.wrapping_shl(layout(size).sign),
            FloatUn::Sqrt => settled(size, ieee::sqrt(size, a, Mode::NEAREST).bits),
            FloatUn::Round(toward) => rounded(size, toward, a),
        }
    }
}

/// 64 ビットの整数 `value` を大きさ `size` へ丸めた値。
///
/// # 契約
/// - 後: 最も近い値 (同じ近さなら偶数) へ丸めたビット @test(vector_nodes_mean_what_the_lane_functions_compute)
///
/// 篩型で絞らない: ビットの並びはどの値でも
#[must_use]
#[flux_rs::spec(fn(Sign, Size, u64) -> u64)]
pub fn from_word(sign: Sign, size: Size, value: u64) -> u64 {
    let near = |value: u64| ieee::from_int(size, value.cast_signed(), Mode::NEAREST).bits;
    if sign == Sign::Signed || value.cast_signed() >= 0 {
        return near(value);
    }
    // 最上位のビットが立つ符号なしの整数: 半分にして (落ちるビットは丸めが見分けるように残す) 変換し、2 倍する。
    let half = near(value >> 1 | value & 1);
    half.wrapping_add(1u64.wrapping_shl(layout(size).fraction))
}

/// 値 `x` を 0 の方へ丸めた、幅 `bits` (32 か 64) の整数。
///
/// # 契約
/// - 前: `bits` は 32 か 64 @caller
/// - 後: 範囲の外は近い方の端、NaN は 0 の整数 (上は 0) @test(vector_nodes_mean_what_the_lane_functions_compute)
///
/// 篩型で絞らない: ビットの並びはどの値でも
#[must_use]
#[flux_rs::spec(fn(Sign, Size, IntWidth, u64) -> u64)]
pub fn to_word(sign: Sign, size: Size, width: IntWidth, x: u64) -> u64 {
    if is_nan(size, x) {
        return 0;
    }
    let (bits, all) = match width {
        IntWidth::Dword => (32u32, u64::from(u32::MAX)),
        IntWidth::Qword => (64, u64::MAX),
    };
    let Layout { fraction, bias, .. } = layout(size);
    let negative = sign_of(size, x) != 0;
    let magnitude = x ^ sign_of(size, x);
    let exponent = exponent_of(size, magnitude);
    // 2 の `up` 乗以上、2 の `up + 1` 乗未満。
    let Some(up) = exponent.checked_sub(bias) else { return 0 };
    let top = 1u64.wrapping_shl(bits.wrapping_sub(1));
    let most = match sign {
        Sign::Signed => bits.wrapping_sub(1),
        Sign::Unsigned => bits,
    };
    if negative && sign == Sign::Unsigned {
        return 0;
    }
    if up >= most {
        return match (sign, negative) {
            (Sign::Signed, true) => top,
            (Sign::Signed, false) => top.wrapping_sub(1),
            (Sign::Unsigned, _) => all,
        };
    }
    let implicit = 1u64.wrapping_shl(fraction);
    let significand = magnitude & implicit.wrapping_sub(1) | implicit;
    let whole = if up >= fraction { significand.wrapping_shl(up.wrapping_sub(fraction)) } else { significand.wrapping_shr(fraction.wrapping_sub(up)) };
    (if negative { 0u64.wrapping_sub(whole) } else { whole }) & all
}

/// 32 ビットの欄の整数を 64 ビットへ広げた値。
///
/// # 契約
/// - 後: 符号つきなら符号を、符号なしなら 0 を広げた値
///
/// 篩型で絞らない: ビットの並びはどの値でも
#[flux_rs::spec(fn(Sign, u64) -> u64)]
fn widened(sign: Sign, value: u64) -> u64 {
    match sign {
        Sign::Signed => signed(Lane::D, value).cast_unsigned(),
        Sign::Unsigned => value,
    }
}

impl Change {
    /// 全ての変換。
    ///
    /// # 契約
    /// - 後: 全ての変換を一度ずつ
    pub(super) fn every() -> impl Iterator<Item = Change> {
        let ints = [Sign::Signed, Sign::Unsigned].into_iter().flat_map(|sign| SIZES.map(|size| [Change::FromInts(sign, size), Change::ToInts(sign, size)])).flatten();
        [Change::Promote, Change::Demote].into_iter().chain(ints)
    }

    /// 値。
    ///
    /// # 契約
    /// - 後: 変換した値 (計算の結果の NaN は決まった NaN)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn(Self, u128) -> u128)]
    pub(super) fn apply(self, a: u128) -> u128 {
        let resized = |from: Size, bits: u64| settled(from.other(), ieee::convert(from, from.other(), bits, Mode::NEAREST).bits);
        // 四つの欄のうち、上の二つは 0。
        let low = |index: u32, value: u64| if index < 2 { value } else { 0 };
        match self {
            Change::Promote => build(Lane::Q, |index| resized(Size::Single, lane(a, Lane::D, index))),
            Change::Demote => build(Lane::D, |index| low(index, resized(Size::Double, lane(a, Lane::Q, index & 1)))),
            Change::FromInts(sign, size) => build(lane_of(size), |index| from_word(sign, size, widened(sign, lane(a, Lane::D, index)))),
            Change::ToInts(sign, Size::Single) => build(Lane::D, |index| to_word(sign, Size::Single, IntWidth::Dword, lane(a, Lane::D, index))),
            Change::ToInts(sign, Size::Double) => build(Lane::D, |index| low(index, to_word(sign, Size::Double, IntWidth::Dword, lane(a, Lane::Q, index & 1)))),
        }
    }
}
