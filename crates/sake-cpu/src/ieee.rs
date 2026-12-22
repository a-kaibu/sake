//! IEEE 754 の単精度と倍精度の算術を、SSE と同じ規則でソフトウェアで正しく丸める。
//!
//! 丸めの方向と、FTZ (小さすぎる結果を 0 にする)・DAZ (非正規化数のオペランドを 0 として読む) は MXCSR から
//! 決める ([`Mode`])。小ささは丸めた後で判定する (x86 の規則。x87 の [`crate::f80`] と同じ)。NaN は SSE の規則:
//! 一つ目のオペランドが NaN ならそれを、そうでなければ二つ目を静かにして返し、無効な演算の結果は負の静かな
//! NaN (不定値)。ここは例外を隠したときの結果と、起きた例外と、結果が小さすぎたか (隠していない下位桁
//! あふれは、不正確でなくても小さすぎれば起きる) を返す。隠していない例外の扱いは実行器が決める。
//!
//! 照らし合わせる相手は、試験を動かしている実 CPU の SSE の命令 (checks/x86-oracle) と、Berkeley TestFloat 3e
//! (checks/testfloat、8086-SSE の規則)。

use core::cmp::Ordering;

use crate::f80::{Exceptions, Rounding, jam, shift_round};

mod approx;

pub use self::approx::{reciprocal, reciprocal_root};

/// IEEE の形式。値は全て定数 (形から計算する引き算を実行時に持たない)。
pub(crate) struct Format {
    /// 仮数のビット数。
    pub(crate) fraction: u32,
    /// 符号のビットの位置 (仮数と指数のビット数の和)。
    pub(crate) sign: u32,
    /// 指数の欄の最大 (全て 1)。
    pub(crate) top: u64,
    /// 指数の偏り。
    pub(crate) bias: i32,
    /// 仮数の欄の全て 1。
    pub(crate) mantissa: u64,
    /// 静かな NaN のビット (仮数の最上位)。
    pub(crate) quiet: u64,
    /// 仮数を 80 ビットの仮数の整数ビットの下へ揃えるずらし (63 - 仮数のビット数)。
    pub(crate) widen: u32,
    /// 80 ビットの仮数から NaN の内容を取るずらし (64 - 仮数のビット数)。
    pub(crate) payload: u32,
    /// 整数ビットを 62 番目に置いた仮数で、丸めるビットの数 (62 - 仮数のビット数)。
    pub(crate) round: u32,
    /// 丸めるビットの半分 (1 << (round - 1))。
    pub(crate) half: u64,
    /// 丸めるビットの全て 1。
    pub(crate) below: u64,
    /// 整数ビットを 63 番目に置いた仮数で、精度より下のビットの全て 1 ((1 << widen) - 1)。
    pub(crate) beyond: u64,
    /// 最大の有限の値の指数と仮数の欄 ((top << fraction) - 1)。
    pub(crate) largest: u64,
}

/// 単精度。
pub(crate) const SINGLE: Format = Format {
    fraction: 23,
    sign: 31,
    top: 0xFF,
    bias: 127,
    mantissa: 0x7F_FFFF,
    quiet: 1 << 22,
    widen: 40,
    payload: 41,
    round: 39,
    half: 1 << 38,
    below: (1 << 39) - 1,
    beyond: (1 << 40) - 1,
    largest: 0x7F7F_FFFF,
};

/// 倍精度。
pub(crate) const DOUBLE: Format = Format {
    fraction: 52,
    sign: 63,
    top: 0x7FF,
    bias: 1023,
    mantissa: 0xF_FFFF_FFFF_FFFF,
    quiet: 1 << 51,
    widen: 11,
    payload: 12,
    round: 10,
    half: 1 << 9,
    below: (1 << 10) - 1,
    beyond: (1 << 11) - 1,
    largest: 0x7FEF_FFFF_FFFF_FFFF,
};

/// 形の定数が、仮数と指数 (`width` ビット) のビット数から決まる値と合う (コンパイルのときにだけ
/// 評価する。桁あふれは比べる値を変え、比べ方が失敗する)。
///
/// # 契約
/// - 後: 形 `format` の定数が、仮数と指数 (`width` ビット) のビット数から決まる値と全て合うとき `true`
///
/// 篩型で絞らない: 戻り値は真偽で、形の定数の照合はビット演算を含む
#[flux_rs::spec(fn(&Format, u32) -> bool)]
const fn consistent(format: &Format, width: u32) -> bool {
    format.sign == format.fraction.wrapping_add(width)
        && format.top == (1u64 << width).wrapping_sub(1)
        && format.bias > 0
        && format.bias.unsigned_abs() == (1u32 << width.wrapping_sub(1)).wrapping_sub(1)
        && format.mantissa == (1u64 << format.fraction).wrapping_sub(1)
        && format.quiet == 1u64 << format.fraction.wrapping_sub(1)
        && format.widen == 63u32.wrapping_sub(format.fraction)
        && format.payload == 64u32.wrapping_sub(format.fraction)
        && format.round == 62u32.wrapping_sub(format.fraction)
        && format.half == 1u64 << format.round.wrapping_sub(1)
        && format.below == (1u64 << format.round).wrapping_sub(1)
        && format.beyond == (1u64 << format.widen).wrapping_sub(1)
        && format.largest == (format.top << format.fraction).wrapping_sub(1)
}

const _: () = assert!(consistent(&SINGLE, 8) && consistent(&DOUBLE, 11));

/// 値の大きさ (単精度か倍精度か)。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Size {
    /// 単精度 (32 ビット。ビットは下位 32 ビットに置く)。
    Single,
    /// 倍精度 (64 ビット)。
    Double,
}

impl Size {
    /// もう一方の大きさ。
    ///
    /// # 契約
    /// - 後: 単精度なら倍精度、倍精度なら単精度 @flux
    #[must_use]
    #[flux_rs::spec(fn(Size[@s]) -> Size[if s == Size::Single { Size::Double } else { Size::Single }])]
    pub const fn other(self) -> Size {
        match self {
            Size::Single => Size::Double,
            Size::Double => Size::Single,
        }
    }

    /// 形式の定数。
    ///
    /// # 契約
    /// - 後: 単精度なら [`SINGLE`]、倍精度なら [`DOUBLE`] @test(ieee_arithmetic_matches_the_reference_cases)
    const fn format(self) -> &'static Format {
        match self {
            Size::Single => &SINGLE,
            Size::Double => &DOUBLE,
        }
    }
}

/// MXCSR が決める丸め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    /// 丸めの方向 (RC)。
    pub rounding: Rounding,
    /// 小さすぎる結果を同じ符号の 0 にする (FTZ が立ち、下位桁あふれを隠しているとき)。
    pub flush: bool,
    /// 非正規化数のオペランドを同じ符号の 0 として読む (DAZ)。
    pub daz: bool,
}

impl Mode {
    /// MXCSR の電源投入の値の丸め方 (最も近い値、FTZ・DAZ なし)。
    pub const NEAREST: Mode = Mode { rounding: Rounding::Nearest, flush: false, daz: false };
}

/// 演算の結果: 例外を隠したときの値のビット、起きた例外、結果が小さすぎたか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ieee {
    /// 値のビット (単精度は下位 32 ビット)。
    pub bits: u64,
    /// 起きた例外 (隠したときの規則: 下位桁あふれは小さすぎて不正確なときだけ)。
    pub raised: Exceptions,
    /// 丸めた後の結果が 0 でなく最小の正規化数より小さかった (隠していない下位桁あふれの条件)。
    pub tiny: bool,
    /// 指数の範囲を限らずに精度だけで丸めても値が変わる (隠していない上位桁あふれ・下位桁あふれのときの PE)。
    pub rounded: bool,
}

impl Ieee {
    /// # 契約
    /// - 後: ビット `bits`、例外 `raised`、小さすぎず、丸めで変わらない @test(sse_instructions_match_the_cpu)
    #[must_use]
    ///
    /// 篩型で絞らない: 値は生のビットの並びで、添字・長さには使わない
    #[flux_rs::spec(fn(u64, Exceptions) -> Ieee)]
    pub const fn exact(bits: u64, raised: Exceptions) -> Ieee {
        Ieee { bits, raised, tiny: false, rounded: false }
    }
}

/// 丸めた結果 (ビット、例外、切り上げたか、小さすぎたか)。
pub(crate) struct Packed {
    /// 値のビット。
    pub(crate) bits: u64,
    /// 起きた例外。
    pub(crate) raised: Exceptions,
    /// 絶対値を切り上げた。
    pub(crate) up: bool,
    /// 丸めた後の結果が最小の正規化数より小さい (0 でない)。
    pub(crate) tiny: bool,
}

/// 符号 `negative`、偏った指数 `field` (整数ビットの位置)、仮数 `significand` (ビット 63 が整数ビットで、下位の
/// ビットは外へ出たビットを寄せたもの) の有限の値を、形式 `format` へ方向 `rounding` で丸める (SoftFloat の
/// roundPackToF32・F64 と同じ規則、小ささは丸めた後で判定)。
///
/// # 契約
/// - 前: `significand` のビット 63 は 1 @caller
/// - 後: 正しく丸めたビット、起きた例外 (不正確・下位桁あふれ・上位桁あふれ)、絶対値を切り上げたか、丸めた後で小さすぎたか @test(ieee_arithmetic_matches_the_reference_cases)
///
/// 篩型で絞らない: 丸めはビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(&Format, bool, i32, u64, Rounding) -> Packed)]
pub(crate) fn round_to(format: &Format, negative: bool, field: i32, significand: u64, rounding: Rounding) -> Packed {
    let sign = u64::from(negative) << format.sign;
    let infinity = format.top << format.fraction;
    // 仮数を、整数ビットが 62 番目のビットに来るよう縮め (SoftFloat と同じ 2 ビットの余り)、外へ出た
    // ビットを寄せる。丸めるビットは下位の format.round ビット。
    let mut sig = jam(significand, 1);
    let nearest = rounding == Rounding::Nearest;
    let increment = if nearest { format.half } else if rounding.away(negative) { format.below } else { 0 };
    let mut raised = Exceptions::NONE;
    if field <= 0 {
        let tiny = field < 0 || sig.checked_add(increment).is_none_or(|sum| sum < (1u64 << 63));
        sig = jam(sig, u32::try_from(1i64 - crate::i32_to_i64(field)).unwrap_or(u32::MAX));
        let (rounded, inexact, up) = shift_round(sig, format.round, rounding, negative);
        if inexact {
            raised = raised.with(Exceptions::PRECISION);
            if tiny {
                raised = raised.with(Exceptions::UNDERFLOW);
            }
        }
        // 繰り上がって最小の正規化数になれば、指数の欄が 1 になる (足すだけで表せる)。
        return Packed { bits: sign | rounded, raised, up, tiny };
    }
    let last = i32::try_from(format.top).unwrap_or(0) - 1;
    if field >= last && (field > last || sig.checked_add(increment).is_none_or(|sum| sum >= (1u64 << 63))) {
        raised = raised.with(Exceptions::OVERFLOW).with(Exceptions::PRECISION);
        return if nearest || rounding.away(negative) {
            Packed { bits: sign | infinity, raised, up: true, tiny: false }
        } else {
            Packed { bits: sign | format.largest, raised, up: false, tiny: false }
        };
    }
    let (rounded, inexact, up) = shift_round(sig, format.round, rounding, negative);
    if inexact {
        raised = raised.with(Exceptions::PRECISION);
    }
    // rounded は整数ビットを含む (繰り上がれば次の指数): 指数の欄へ (field - 1) を足すと整数ビットが
    // 欄の 1 を足す。
    let packed = (u64::try_from(field - 1).unwrap_or(0) << format.fraction).wrapping_add(rounded);
    Packed { bits: sign | packed, raised, up, tiny: false }
}

/// 読んだオペランド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operand {
    /// NaN (信号を出す NaN か)。
    Nan(bool),
    /// 無限大。
    Infinity,
    /// 0 (DAZ で 0 として読んだ非正規化数を含む)。
    Zero,
    /// 0 でない有限の値: 仮数 (ビット 63 が整数ビット) / 2^63 × 2^指数。
    Finite(i32, u64),
}

/// 読んだオペランドと符号と、非正規化数を読んだか (DE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Unpacked {
    /// 負。
    negative: bool,
    /// 値。
    operand: Operand,
    /// 非正規化数を値として読んだ (DAZ のときは 0 として読むので立たない)。
    denormal: bool,
}

/// 形式 `format` のビット `bits` を読む。
///
/// # 契約
/// - 後: 符号と値の種類と値 (有限なら正規化した仮数と偏らない指数)、非正規化数を値として読んだか。DAZ なら非正規化数は同じ符号の 0 @test(ieee_arithmetic_matches_the_reference_cases)
///
/// 篩型で絞らない: 取り出しはビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(&Format, u64, bool) -> Unpacked)]
fn unpack(format: &Format, bits: u64, daz: bool) -> Unpacked {
    let negative = (bits >> format.sign) & 1 != 0;
    let field = (bits >> format.fraction) & format.top;
    let mantissa = bits & format.mantissa;
    let plain = |operand| Unpacked { negative, operand, denormal: false };
    if field == format.top {
        return plain(if mantissa == 0 { Operand::Infinity } else { Operand::Nan(mantissa & format.quiet == 0) });
    }
    if field == 0 {
        if mantissa == 0 || daz {
            return plain(Operand::Zero);
        }
        let shift = mantissa.leading_zeros();
        let exponent = 63i32.wrapping_sub(crate::count_to_i32(shift)).wrapping_add(1).wrapping_sub(format.bias).wrapping_sub(i32::try_from(format.fraction).unwrap_or(0));
        return Unpacked { negative, operand: Operand::Finite(exponent, mantissa << (shift & 63)), denormal: true };
    }
    let exponent = i32::try_from(field).unwrap_or(0).wrapping_sub(format.bias);
    plain(Operand::Finite(exponent, (1u64 << 63) | (mantissa << format.widen)))
}

/// 形式 `format` の不定値 (負の静かな NaN)。
///
/// # 契約
/// - 後: 符号が 1、指数が全て 1、仮数が静かな NaN の印だけのビット @test(ieee_arithmetic_matches_the_reference_cases)
///
/// 篩型で絞らない: 不定値は決まったビットの並びで、添字・長さには使わない
#[flux_rs::spec(fn(&Format) -> u64)]
const fn indefinite(format: &Format) -> u64 {
    (1u64 << format.sign) | (format.top << format.fraction) | format.quiet
}

/// 形式 `format` の、符号 `negative` の無限大。
///
/// # 契約
/// - 後: 符号 `negative`、指数が全て 1、仮数が 0 のビット
///
/// 篩型で絞らない: 無限大は決まったビットの並びで、添字・長さには使わない
#[flux_rs::spec(fn(&Format, bool) -> u64)]
const fn infinity(format: &Format, negative: bool) -> u64 {
    (if negative { 1u64 << format.sign } else { 0 }) | (format.top << format.fraction)
}

/// 符号 `negative` の有限の値 `significand` (128 ビット、0 でない) / 2^127 × 2^`exponent` を形式 `format` へ丸め、
/// FTZ を当てる。
///
/// # 契約
/// - 前: `significand` は 0 でない @caller
/// - 後: 値を正しく丸めたビットと例外と小ささ。FTZ (mode.flush) で小さすぎれば同じ符号の 0 と、下位桁あふれと不正確 @test(ieee_arithmetic_matches_the_reference_cases)
///
/// 篩型で絞らない: 詰め込みはビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(&Format, Mode, bool, i32, u128) -> Ieee)]
fn finish(format: &Format, mode: Mode, negative: bool, exponent: i32, significand: u128) -> Ieee {
    let shift = significand.leading_zeros();
    let normal = significand << (shift & 127);
    let high = u64::try_from(normal >> 64).unwrap_or(u64::MAX);
    let low = u64::try_from(normal & u128::from(u64::MAX)).unwrap_or(0);
    let sig = high | u64::from(low != 0);
    let field = exponent.saturating_sub(i32::try_from(shift).unwrap_or(0)).saturating_add(format.bias);
    let packed = round_to(format, negative, field, sig, mode.rounding);
    // 精度の下のビット (整数ビットの下の format.fraction ビットより下)。
    let rounded = sig & format.beyond != 0;
    if mode.flush && packed.tiny {
        let sign = if negative { 1u64 << format.sign } else { 0 };
        return Ieee { bits: sign, raised: Exceptions::UNDERFLOW.with(Exceptions::PRECISION), tiny: true, rounded };
    }
    Ieee { bits: packed.bits, raised: packed.raised, tiny: packed.tiny, rounded }
}

/// 二つのオペランドのどちらかが NaN なら、SSE の規則の結果 (一つ目が NaN ならそれを、そうでなければ二つ目を
/// 静かにした値。どちらかが信号を出す NaN なら無効な演算)。
///
/// # 契約
/// - 拒む: どちらも NaN でなければ `None`
/// - 後: 一つ目が NaN なら一つ目、そうでなければ二つ目を静かにしたビットと、信号を出す NaN があれば無効な演算 @test(ieee_arithmetic_matches_the_reference_cases)
///
/// 篩型で絞らない: NaN の伝播はビットの並びで、値は篩型に載らない
#[flux_rs::spec(fn(&Format, u64, Unpacked, u64, Unpacked) -> Option<Ieee>)]
const fn nans(format: &Format, a: u64, x: Unpacked, b: u64, y: Unpacked) -> Option<Ieee> {
    let signaling = matches!(x.operand, Operand::Nan(true)) || matches!(y.operand, Operand::Nan(true));
    let raised = if signaling { Exceptions::INVALID } else { Exceptions::NONE };
    match (x.operand, y.operand) {
        (Operand::Nan(_), _) => Some(Ieee::exact(a | format.quiet, raised)),
        (_, Operand::Nan(_)) => Some(Ieee::exact(b | format.quiet, raised)),
        (Operand::Infinity | Operand::Zero | Operand::Finite(..), Operand::Infinity | Operand::Zero | Operand::Finite(..)) => None,
    }
}

/// 二つのオペランドのどちらかを非正規化数として読んだら DE。
///
/// # 契約
/// - 後: どちらかを非正規化数として読んだなら DE、そうでなければ例外なし
const fn denormals(x: Unpacked, y: Unpacked) -> Exceptions {
    if x.denormal || y.denormal { Exceptions::DENORMAL } else { Exceptions::NONE }
}

/// 二つのオペランドの演算の共通の形: 読み、NaN を SSE の規則で返し、`body` が値を決め、非正規化数を読んだら DE を
/// 足す (無効な演算と 0 による除算は DE を伴わない。実 CPU で確かめた)。`flip` なら二つ目の符号を変えて読む。
///
/// # 契約
/// - 後: どちらかが NaN なら [`nans`] の結果、そうでなければ `body` の結果に、無効な演算・0 による除算でなく非正規化数を読んでいれば DE を足したもの @test(ieee_arithmetic_matches_the_reference_cases)
///
/// 篩型で絞らない: 演算はビットの並びの浮動小数点の算術で、値は篩型に載らない
#[flux_rs::spec(fn(Size, u64, u64, Mode, bool, F) -> Ieee)]
fn pair<F: FnOnce(&Format, Unpacked, Unpacked) -> Ieee>(size: Size, a: u64, b: u64, mode: Mode, flip: bool, body: F) -> Ieee {
    let format = size.format();
    let x = unpack(format, a, mode.daz);
    let mut y = unpack(format, b, mode.daz);
    if let Some(nan) = nans(format, a, x, b, y) {
        return nan;
    }
    if flip {
        y.negative = !y.negative;
    }
    with_denormals(body(format, x, y), denormals(x, y))
}

/// 結果に DE を足す (無効な演算と 0 による除算なら足さない)。
///
/// # 契約
/// - 後: `result` が無効な演算か 0 による除算を含めば `result`、そうでなければ例外に `denormal` を足したもの
const fn with_denormals(result: Ieee, denormal: Exceptions) -> Ieee {
    if result.raised.contains(Exceptions::INVALID) || result.raised.contains(Exceptions::ZERO_DIVIDE) {
        result
    } else {
        Ieee { raised: result.raised.with(denormal), ..result }
    }
}

/// `a + b` (`subtract` なら `a - b`)。
///
/// # 契約
/// - 後: 和 (差) を正しく丸めた値と例外 (SSE の ADDSS・ADDSD・SUBSS・SUBSD と同じ)。∞ - ∞ は不定値と無効な演算、ちょうど 0 になる和は最も近い値・正・0 の方向の丸めで +0、負の方向で -0 @test(ieee_arithmetic_matches_the_reference_cases)
#[must_use]
///
/// 篩型で絞らない: 加算はビットの並びの浮動小数点の算術で、値は篩型に載らない
#[flux_rs::spec(fn(Size, u64, u64, bool, Mode) -> Ieee)]
pub fn add(size: Size, a: u64, b: u64, subtract: bool, mode: Mode) -> Ieee {
    pair(size, a, b, mode, subtract, |format, x, y| match (x.operand, y.operand) {
        (Operand::Infinity, Operand::Infinity) if x.negative != y.negative => Ieee::exact(indefinite(format), Exceptions::INVALID),
        (Operand::Infinity, _) => Ieee::exact(infinity(format, x.negative), Exceptions::NONE),
        (_, Operand::Infinity) => Ieee::exact(infinity(format, y.negative), Exceptions::NONE),
        (Operand::Zero, Operand::Zero) => {
            let negative = if x.negative == y.negative { x.negative } else { mode.rounding == Rounding::Down };
            Ieee::exact(if negative { 1u64 << format.sign } else { 0 }, Exceptions::NONE)
        }
        (Operand::Zero, Operand::Finite(exponent, sig)) => finish(format, mode, y.negative, exponent, u128::from(sig) << 64),
        (Operand::Finite(exponent, sig), Operand::Zero) => finish(format, mode, x.negative, exponent, u128::from(sig) << 64),
        (Operand::Finite(ea, sa), Operand::Finite(eb, sb)) => {
            // 絶対値の大きい方を一つ目にする。
            let ((ea, sa, na), (eb, sb, nb)) = if (ea, sa) >= (eb, sb) { ((ea, sa, x.negative), (eb, sb, y.negative)) } else { ((eb, sb, y.negative), (ea, sa, x.negative)) };
            // 整数ビットを 125 番目に置き (繰り上がりの 2 ビットを空ける)、小さい方を揃えて外へ出たビットを寄せる。
            let big = u128::from(sa) << 62;
            let gap = u32::try_from(ea.saturating_sub(eb)).unwrap_or(u32::MAX);
            let small = jam128(u128::from(sb) << 62, gap);
            let sum = if na == nb { big.saturating_add(small) } else { big.saturating_sub(small) };
            let down = mode.rounding == Rounding::Down;
            if sum == 0 {
                Ieee::exact(if down { 1u64 << format.sign } else { 0 }, Exceptions::NONE)
            } else {
                // sum / 2^125 × 2^ea = (sum / 2^127) × 2^(ea + 2)
                finish(format, mode, na, ea.saturating_add(2), sum)
            }
        }
        (Operand::Nan(_), _) | (_, Operand::Nan(_)) => Ieee::exact(indefinite(format), Exceptions::INVALID),
    })
}

/// `value >> count` で、外へ出たビットを最下位へ寄せる (128 ビット)。
///
/// # 契約
/// - 後: `value >> count` に、外へ出たビットが一つでも 1 なら最下位を 1 にした値。`count` が 128 以上なら `value` が 0 でないかだけ
///
/// 篩型で絞らない: ずらしはビット演算で、値は篩型に載らない。回数は全ての値を受け付ける
#[flux_rs::spec(fn(u128, u32) -> u128)]
const fn jam128(value: u128, count: u32) -> u128 {
    if count == 0 {
        value
    } else if count < 128 {
        (value >> count) | if value << (128 - count) != 0 { 1 } else { 0 }
    } else if value != 0 {
        1
    } else {
        0
    }
}

/// `a × b`。
///
/// # 契約
/// - 後: 積を正しく丸めた値と例外 (SSE の MULSS・MULSD と同じ)。0 × ∞ は不定値と無効な演算 @test(ieee_arithmetic_matches_the_reference_cases)
#[must_use]
///
/// 篩型で絞らない: 乗算はビットの並びの浮動小数点の算術で、値は篩型に載らない
#[flux_rs::spec(fn(Size, u64, u64, Mode) -> Ieee)]
pub fn mul(size: Size, a: u64, b: u64, mode: Mode) -> Ieee {
    pair(size, a, b, mode, false, |format, x, y| {
        let negative = x.negative != y.negative;
        match (x.operand, y.operand) {
            (Operand::Infinity, Operand::Zero) | (Operand::Zero, Operand::Infinity) => Ieee::exact(indefinite(format), Exceptions::INVALID),
            (Operand::Infinity, _) | (_, Operand::Infinity) => Ieee::exact(infinity(format, negative), Exceptions::NONE),
            (Operand::Zero, _) | (_, Operand::Zero) => Ieee::exact(if negative { 1u64 << format.sign } else { 0 }, Exceptions::NONE),
            // (sa / 2^63)(sb / 2^63) = product / 2^126 = (product / 2^127) × 2
            (Operand::Finite(ea, sa), Operand::Finite(eb, sb)) => finish(format, mode, negative, ea.saturating_add(eb).saturating_add(1), u128::from(sa).wrapping_mul(u128::from(sb))),
            (Operand::Nan(_), _) | (_, Operand::Nan(_)) => Ieee::exact(indefinite(format), Exceptions::INVALID),
        }
    })
}

/// `a ÷ b`。
///
/// # 契約
/// - 後: 商を正しく丸めた値と例外 (SSE の DIVSS・DIVSD と同じ)。0 ÷ 0 と ∞ ÷ ∞ は不定値と無効な演算、0 でない有限の値 ÷ 0 は ∞ と 0 による除算 @test(ieee_arithmetic_matches_the_reference_cases)
#[must_use]
///
/// 篩型で絞らない: 除算はビットの並びの浮動小数点の算術で、値は篩型に載らない
#[flux_rs::spec(fn(Size, u64, u64, Mode) -> Ieee)]
pub fn div(size: Size, a: u64, b: u64, mode: Mode) -> Ieee {
    pair(size, a, b, mode, false, |format, x, y| {
        let negative = x.negative != y.negative;
        match (x.operand, y.operand) {
            (Operand::Infinity, Operand::Infinity) | (Operand::Zero, Operand::Zero) => Ieee::exact(indefinite(format), Exceptions::INVALID),
            (Operand::Infinity, _) => Ieee::exact(infinity(format, negative), Exceptions::NONE),
            (_, Operand::Infinity) | (Operand::Zero, _) => Ieee::exact(if negative { 1u64 << format.sign } else { 0 }, Exceptions::NONE),
            (Operand::Finite(..), Operand::Zero) => Ieee::exact(infinity(format, negative), Exceptions::ZERO_DIVIDE),
            (Operand::Finite(ea, sa), Operand::Finite(eb, sb)) => {
                // (sa × 2^64) ÷ sb は 2^63 より大きく 2^65 より小さい。商 / 2^64 × 2^(ea - eb) = (商 / 2^127) × 2^(ea - eb + 63)
                let dividend = u128::from(sa) << 64;
                let divisor = u128::from(sb);
                let quotient = dividend.checked_div(divisor).unwrap_or(0);
                let rest = dividend.checked_rem(divisor).unwrap_or(0);
                // 商を左へ寄せてから、余りがあれば最下位を立てる (寄せた商の下のビットは 0)。
                let shift = quotient.leading_zeros().saturating_sub(1);
                let sig = (quotient << (shift & 127)) | u128::from(rest != 0);
                let exponent = ea.saturating_sub(eb).saturating_add(63).saturating_sub(i32::try_from(shift).unwrap_or(0));
                finish(format, mode, negative, exponent, sig)
            }
            (Operand::Nan(_), _) | (_, Operand::Nan(_)) => Ieee::exact(indefinite(format), Exceptions::INVALID),
        }
    })
}

/// `a` の平方根。
///
/// # 契約
/// - 後: 平方根を正しく丸めた値と例外 (SSE の SQRTSS・SQRTSD と同じ)。-0 は -0、負の値 (0 を除く) は不定値と無効な演算、NaN は静かにして返す (信号を出す NaN なら無効な演算) @test(ieee_arithmetic_matches_the_reference_cases)
#[must_use]
///
/// 篩型で絞らない: 平方根はビットの並びの浮動小数点の算術で、値は篩型に載らない
#[flux_rs::spec(fn(Size, u64, Mode) -> Ieee)]
pub fn sqrt(size: Size, a: u64, mode: Mode) -> Ieee {
    let format = size.format();
    let x = unpack(format, a, mode.daz);
    let raised = if x.denormal { Exceptions::DENORMAL } else { Exceptions::NONE };
    let result = match x.operand {
        Operand::Nan(signaling) => return Ieee::exact(a | format.quiet, if signaling { Exceptions::INVALID } else { Exceptions::NONE }),
        Operand::Zero => Ieee::exact(if x.negative { 1u64 << format.sign } else { 0 }, Exceptions::NONE),
        Operand::Infinity | Operand::Finite(..) if x.negative => Ieee::exact(indefinite(format), Exceptions::INVALID),
        Operand::Infinity => Ieee::exact(infinity(format, false), Exceptions::NONE),
        Operand::Finite(exponent, sig) => {
            // 値 = sig × 2^(exponent - 63)。指数が奇数なら仮数を 2 倍して指数を偶数にし、平方根の 63 ビット以上が
            // 整数として出るよう 2^62 (か 2^63) を掛ける: n = sig × 2^k、値 = n × 2^(exponent - 63 - k)、
            // exponent - 63 - k は偶数。
            let k: u32 = if exponent & 1 == 0 { 63 } else { 64 };
            let n = u128::from(sig) << k;
            let root = n.isqrt();
            let inexact = root.wrapping_mul(root) != n;
            // 値の平方根 = root × 2^((exponent - 63 - k) / 2) = (root / 2^127) × 2^((exponent - 63 - k) / 2 + 127)
            let half = ((crate::i32_to_i64(exponent) - 63 - crate::i32_to_i64(crate::count_to_i32(k))) / 2).wrapping_add(127);
            // 根の下に不正確のビットを足す (根を 64 ビット上げたので下位の 64 ビットは空き)。
            let sig = (root << 64).wrapping_add(u128::from(inexact));
            finish(format, mode, false, i32::try_from(half.wrapping_sub(64)).unwrap_or(0), sig)
        }
    };
    with_denormals(result, raised)
}

/// DAZ を当てたビット (非正規化数を同じ符号の 0 にする)。
///
/// # 契約
/// - 後: `daz` で `bits` が非正規化数なら同じ符号の 0、それ以外は `bits` @test(ieee_arithmetic_matches_the_reference_cases)
///
/// 篩型で絞らない: 非正規化数を 0 として読むかはビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(&Format, u64, bool) -> u64)]
const fn zeroed(format: &Format, bits: u64, daz: bool) -> u64 {
    if daz && (bits >> format.fraction) & format.top == 0 { bits & (1u64 << format.sign) } else { bits }
}

/// 二つの値の比較 (COMISS・UCOMISS・CMPSS の述語の元)。`signaling` なら静かな NaN でも無効な演算。
///
/// # 契約
/// - 後: 順序 (どちらかが NaN なら `None`、+0 と -0 は等しい) と例外 (信号を出す NaN か、`signaling` で NaN があれば無効な演算。NaN が無く非正規化数を読めば DE) @test(ieee_arithmetic_matches_the_reference_cases)
#[must_use]
///
/// 篩型で絞らない: 比較はビットの並びの浮動小数点の算術で、値は篩型に載らない
#[flux_rs::spec(fn(Size, u64, u64, bool, bool) -> (Option<Ordering>, Exceptions))]
pub fn compare(size: Size, a: u64, b: u64, signaling: bool, daz: bool) -> (Option<Ordering>, Exceptions) {
    let format = size.format();
    let x = unpack(format, a, daz);
    let y = unpack(format, b, daz);
    let nan = |operand: Operand| match operand {
        Operand::Nan(signal) => Some(signal),
        Operand::Infinity | Operand::Zero | Operand::Finite(..) => None,
    };
    match (nan(x.operand), nan(y.operand)) {
        (None, None) => {}
        (first, second) => {
            let invalid = signaling || first == Some(true) || second == Some(true);
            return (None, if invalid { Exceptions::INVALID } else { Exceptions::NONE });
        }
    }
    let key = |value: Unpacked| -> (i8, i32, u64) {
        match value.operand {
            Operand::Infinity => (if value.negative { -2 } else { 2 }, 0, 0),
            Operand::Finite(exponent, sig) => (if value.negative { -1 } else { 1 }, exponent, sig),
            Operand::Zero | Operand::Nan(_) => (0, 0, 0),
        }
    };
    let (sx, ex, mx) = key(x);
    let (sy, ey, my) = key(y);
    // 符号の違う値・無限大・0 は種類の順で決まり、同じ符号の有限の値は絶対値 (指数、仮数) の順 (負なら逆)。
    let order = if sx != sy {
        sx.cmp(&sy)
    } else if sx > 0 {
        (ex, mx).cmp(&(ey, my))
    } else {
        (ey, my).cmp(&(ex, mx))
    };
    (Some(order), denormals(x, y))
}

/// MINSS・MAXSS (`max` なら大きい方)。どちらかが NaN か、どちらも 0 なら二つ目をそのまま返す。
///
/// # 契約
/// - 後: 小さい方 (`max` なら大きい方) のビット (DAZ を当てた後)。どちらかが NaN か、どちらも 0 (符号によらず) なら二つ目。NaN があれば無効な演算、NaN が無く非正規化数を読めば DE @test(ieee_arithmetic_matches_the_reference_cases)
#[must_use]
///
/// 篩型で絞らない: 選択はビットの並びの浮動小数点の算術で、値は篩型に載らない
#[flux_rs::spec(fn(Size, u64, u64, bool, bool) -> Ieee)]
pub fn min_max(size: Size, a: u64, b: u64, max: bool, daz: bool) -> Ieee {
    let format = size.format();
    let (order, raised) = compare(size, a, b, true, daz);
    let (a, b) = (zeroed(format, a, daz), zeroed(format, b, daz));
    let first = match order {
        Some(Ordering::Less) => !max,
        Some(Ordering::Greater) => max,
        Some(Ordering::Equal) | None => false,
    };
    Ieee::exact(if first { a } else { b }, raised)
}

/// 大きさ `from` の値を大きさ `to` へ (CVTSS2SD・CVTSD2SS)。
///
/// # 契約
/// - 後: 値を `to` へ正しく丸めた値と例外。NaN は静かにして内容の上位のビットを残す (信号を出す NaN なら無効な演算) @test(ieee_arithmetic_matches_the_reference_cases)
#[must_use]
///
/// 篩型で絞らない: 変換はビットの並びの浮動小数点の算術で、値は篩型に載らない
#[flux_rs::spec(fn(Size, Size, u64, Mode) -> Ieee)]
pub fn convert(from: Size, to: Size, bits: u64, mode: Mode) -> Ieee {
    let source = from.format();
    let target = to.format();
    let x = unpack(source, bits, mode.daz);
    let sign = if x.negative { 1u64 << target.sign } else { 0 };
    let raised = if x.denormal { Exceptions::DENORMAL } else { Exceptions::NONE };
    let result = match x.operand {
        Operand::Nan(signaling) => {
            let payload = bits & source.mantissa;
            let payload = if target.fraction >= source.fraction { payload << (target.fraction - source.fraction) } else { payload >> (source.fraction - target.fraction) };
            return Ieee::exact(sign | (target.top << target.fraction) | target.quiet | payload, if signaling { Exceptions::INVALID } else { Exceptions::NONE });
        }
        Operand::Infinity => Ieee::exact(sign | (target.top << target.fraction), Exceptions::NONE),
        Operand::Zero => Ieee::exact(sign, Exceptions::NONE),
        Operand::Finite(exponent, sig) => finish(target, mode, x.negative, exponent, u128::from(sig) << 64),
    };
    Ieee { raised: result.raised.with(raised), ..result }
}

/// 符号つき整数から (CVTSI2SS・CVTSI2SD)。
///
/// # 契約
/// - 後: `value` を大きさ `size` へ正しく丸めた値と例外 (0 は +0) @test(ieee_arithmetic_matches_the_reference_cases)
#[must_use]
///
/// 篩型で絞らない: 整数からの変換はビットの並べ替えで、値は篩型に載らない
#[flux_rs::spec(fn(Size, i64, Mode) -> Ieee)]
pub fn from_int(size: Size, value: i64, mode: Mode) -> Ieee {
    let format = size.format();
    if value == 0 {
        return Ieee::exact(0, Exceptions::NONE);
    }
    // |value| / 2^127 × 2^127
    finish(format, mode, value < 0, 127, u128::from(value.unsigned_abs()))
}

/// 変換先の符号つきの整数の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntWidth {
    /// 32 ビット。
    Dword,
    /// 64 ビット。
    Qword,
}

/// 幅 `width` の符号つきの整数へ (CVTSS2SI・CVTSD2SI、`truncate` なら CVTTSS2SI・CVTTSD2SI)。
///
/// # 契約
/// - 後: 値を方向 (`truncate` なら 0 の方向) で整数へ丸めたビットと例外 (不正確なら PE)。NaN・∞・範囲の外は整数の不定値 (符号のビットだけが 1) と無効な演算。幅の上のビットは 0 @test(ieee_arithmetic_matches_the_reference_cases)
#[must_use]
///
/// 篩型で絞らない: 整数への変換はビットの並べ替えと丸めで、値は篩型に載らない
#[flux_rs::spec(fn(Size, u64, Mode, bool, IntWidth) -> (u64, Exceptions))]
pub fn to_int(size: Size, bits: u64, mode: Mode, truncate: bool, width: IntWidth) -> (u64, Exceptions) {
    // (値の最上位のビットの位置の上限、符号のビット、幅の全てのビット)
    let (top, sign, mask): (i32, u64, u64) = match width {
        IntWidth::Dword => (31, 0x8000_0000, 0xFFFF_FFFF),
        IntWidth::Qword => (63, 0x8000_0000_0000_0000, u64::MAX),
    };
    let indefinite = (sign, Exceptions::INVALID);
    let format = size.format();
    let x = unpack(format, bits, mode.daz);
    let rounding = if truncate { Rounding::Zero } else { mode.rounding };
    match x.operand {
        Operand::Nan(_) | Operand::Infinity => indefinite,
        Operand::Zero => (0, Exceptions::NONE),
        Operand::Finite(exponent, sig) => {
            if exponent > top {
                return indefinite;
            }
            // 値 = sig × 2^(exponent - 63): 整数の部分は sig >> (63 - exponent)。
            let shift = u32::try_from(63i64 - crate::i32_to_i64(exponent)).unwrap_or(u32::MAX);
            let (magnitude, inexact, _) = shift_round(sig, shift, rounding, x.negative);
            // 負の数だけが、絶対値で符号のビットと同じ大きさになれる。
            if magnitude > sign || (magnitude == sign && !x.negative) {
                return indefinite;
            }
            let value = if x.negative { 0u64.wrapping_sub(magnitude) } else { magnitude };
            (value & mask, if inexact { Exceptions::PRECISION } else { Exceptions::NONE })
        }
    }
}
