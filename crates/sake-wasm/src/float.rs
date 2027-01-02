//! 80 ビットの値のままの x87 の計算 ([`EXPORT`]): 翻訳したブロックが、参照実行器と同じ関数 (sake-cpu の [`F80`]) を呼ぶ口。
//!
//! 最適化の段の x87 の形 ([`crate::compiler::Shape`]) のうち、f64 の二つの形は、制御語が 53 ビットか 24 ビットの精度のときだけ
//! Wasm の f64 の命令で計算する。64 ビットの精度のプログラムと、二つの精度を行き来するブロックは 80 ビットの形で走り、レジスタの値を (仮数 i64、符号と指数 i32) の
//! 局所変数の組で持って、丸めの要る計算だけをこの口に任せる。積む・入れ替える・符号を変える命令は呼び出しを作らない。
//!
//! 計算の結果は値と [`Answer::meta`] の二つ。起きた例外が不正確 (PE) だけなら結果をそのまま使い、他の例外が起きるなら
//! [`REFUSED`] を立てる (ブロックは命令の前の状態で参照実行器へ抜け、隠し方と待たせ方は参照実行器が決める)。

use sake_isa::{Operands, QuietNan};
use sake_cpu::Width;
use sake_cpu::alu::low32;
use sake_cpu::f80::{Exceptions, F80, Function, Precision, Rounded, Rounding, Trig};
use sake_cpu::fpu::{C0, C1, C2, C3, CONDITIONS, LazyC1, condition, examine};
use sake_num::{Absent, OrAbsent as _};
use wasm_encoder::ValType;

mod op;
pub use self::op::{Op};

/// ブロックが import する名前 (`env` の中)。
pub const EXPORT: &str = "float";
/// 引数: 演算の番号 ([`Op::number`])、制御語、一つ目の値 (仮数、符号と指数)、二つ目の値。
pub const PARAMS: [ValType; 6] = [ValType::I32, ValType::I32, ValType::I64, ValType::I32, ValType::I64, ValType::I32];
/// 結果: 値 (80 ビットの値なら仮数、変換なら整数か IEEE のビット、状態語だけを変える演算なら 0) と [`Answer::meta`]。
pub const RESULTS: [ValType; 2] = [ValType::I64, ValType::I32];

/// 不正確の他の例外が起きる ([`Answer::meta`] のビット)。
pub const REFUSED: u32 = 1 << 31;
/// 状態語のビットを置く位置 ([`Answer::meta`] の中)。
pub const STATUS_SHIFT: u32 = 16;
/// [`Answer::meta`] が持つ状態語のビット: PE と、C1 (切り上げたか) と他の条件の符号。
pub const STATUS: u16 = 0x20 | CONDITIONS;
const _: () = assert!(STATUS == 0x4720 && Exceptions::PRECISION.bits() == 0x20, "PE は状態語と同じ位置");

/// 計算の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answer {
    /// 値 (80 ビットの値なら仮数)。
    pub value: u64,
    /// 下位 16 ビットが符号と指数 (80 ビットの値のとき。他は 0)、[`STATUS_SHIFT`] から状態語の PE と条件の符号、[`REFUSED`]。
    pub meta: u32,
}

impl Answer {
    /// 断る答え。
    const REFUSED: Answer = Answer { value: 0, meta: REFUSED };

    /// 状態語のビット `status` だけの答え。
    fn status(status: u16) -> Answer {
        Answer { value: 0, meta: u32::from(status) << STATUS_SHIFT }
    }

    /// 断る答えならそのまま、でなければ状態語のビット `status` を足した答え。
    fn with(self, status: u16) -> Answer {
        if self.meta & REFUSED != 0 { self } else { Answer { meta: self.meta | u32::from(status) << STATUS_SHIFT, ..self } }
    }

    /// 値 `value` と符号・指数 `sign_exponent`、例外 `raised` が不正確だけなら PE と切り上げたか `up`、他の例外もあれば REFUSED だけの答え。
    fn new(value: u64, sign_exponent: u16, raised: Exceptions, up: bool) -> Answer {
        if !Exceptions::PRECISION.contains(raised) {
            return Answer::REFUSED;
        }
        let status = raised.bits() | if up { C1 } else { 0 };
        Answer { value, meta: u32::from(sign_exponent) | u32::from(status) << STATUS_SHIFT }
    }

    /// # 契約
    /// - 後: 丸めた 80 ビットの値 `rounded` の答え。小さすぎる結果で制御語 `control` が下位桁あふれを隠していなければ、正確でも REFUSED だけ (参照実行器は指数をずらした値を書き、下位桁あふれを起こす) @test(an_exact_tiny_result_is_refused_only_while_underflow_is_unmasked)
    fn rounded(rounded: Rounded, control: u16) -> Answer {
        Answer::new(rounded.value.significand, rounded.value.sign_exponent, rounded.raised_under(control), rounded.up)
    }
}

/// 演算 `op` を、制御語 `control` の精度と丸めで `a` と `b` に施す。
///
/// # 契約
/// - 後: 参照実行器の x87 の命令と同じ計算の値と、不正確だけが起きたなら PE と切り上げたか、命令が書く条件の符号。無効な演算・非正規化数・0 での割り算・上位桁あふれ・下位桁あふれ (隠していなければ正確な小さすぎる結果も) が起きるか、命令が結果か条件の符号の一部を書かない値 (F2XM1・三角関数の範囲の外、NaN の正接と余り) なら REFUSED @test(float_answers_match_the_reference_instructions)
#[must_use]
pub fn compute(op: Op, control: u16, a: F80, b: F80) -> Answer {
    let (precision, rounding) = (Precision::from_control(control), Rounding::from_control(control));
    let compare = |signaling| {
        let (order, raised) = a.compare(b, signaling);
        Answer::new(0, 0, raised, false).with(condition(order))
    };
    let integer = |integer, rounding| {
        let (value, raised, up) = a.to_int(integer, rounding);
        Answer::new(value.cast_unsigned(), 0, raised.without_denormal(), up)
    };
    let whole = |value: i64| {
        let value = F80::from_i64(value);
        Answer::new(value.significand, value.sign_exponent, Exceptions::NONE, false)
    };
    let trig = |function| match a.trig(function, rounding) {
        // FPTAN が積む値は 1 (NaN の正接だけは NaN)。
        Trig::Values(_, second) if function == Function::Tan && second.value != F80::ONE => Answer::REFUSED,
        Trig::Values(value, _) => Answer::rounded(value, control),
        Trig::OutOfRange => Answer::REFUSED,
    };
    let remainder = |nearest| {
        let remainder = a.remainder(b, nearest);
        let Some(quotient) = remainder.quotient else { return Answer::REFUSED };
        // 商の下位 3 ビットは C0・C3・C1 (余りは厳密なので切り上げは無い)。
        let mut shown = if remainder.partial { C2 } else { 0 };
        for (bit, flag) in [(4, C0), (2, C3), (1, C1)] {
            if quotient & bit != 0 {
                shown |= flag;
            }
        }
        Answer::rounded(remainder.value, control).with(shown)
    };
    match op {
        Op::Add => Answer::rounded(a.add(b, precision, rounding), control),
        Op::Sub => Answer::rounded(a.sub(b, precision, rounding), control),
        Op::Mul => Answer::rounded(a.mul(b, precision, rounding), control),
        Op::Div => Answer::rounded(a.div(b, precision, rounding), control),
        Op::Sqrt => Answer::rounded(a.sqrt(precision, rounding), control),
        Op::Round => Answer::rounded(a.round_int(rounding), control),
        Op::Compare => compare(QuietNan::Raises),
        Op::CompareQuiet => compare(QuietNan::Passes),
        Op::FromSingle => Answer::rounded(F80::from_f32_bits(low32(a.significand)), control),
        Op::FromDouble => Answer::rounded(F80::from_f64_bits(a.significand), control),
        Op::FromShort => whole(i64::from(Width::W16.sign_extend(low32(a.significand)).cast_signed())),
        Op::FromWord => whole(i64::from(low32(a.significand).cast_signed())),
        Op::FromInteger => whole(a.significand.cast_signed()),
        Op::ToSingle => {
            let (bits, raised, up) = a.store_f32(control);
            Answer::new(u64::from(bits), 0, raised, up)
        }
        Op::ToDouble => {
            let (bits, raised, up) = a.store_f64(control);
            Answer::new(bits, 0, raised, up)
        }
        Op::ToInteger(width) => integer(width, rounding),
        Op::Truncate(width) => integer(width, Rounding::Zero),
        Op::Scale => Answer::rounded(a.scale(b, rounding), control),
        Op::Exp2Minus1 => a.exp2_minus_1(rounding).map(|value| Answer::rounded(value, control)).absent(Absent::Declined, Answer::REFUSED),
        Op::Log2 => Answer::rounded(a.log2_times(b, false, rounding), control),
        Op::Log2Plus1 => Answer::rounded(a.log2_times(b, true, rounding), control),
        Op::Atan => Answer::rounded(a.atan2(b, rounding), control),
        Op::Sin => trig(Function::Sin),
        Op::Cos => trig(Function::Cos),
        Op::Tan => trig(Function::Tan),
        Op::Exponent => Answer::rounded(a.extract().exponent, control),
        Op::Significand => {
            let parts = a.extract();
            // 命令は二つの結果を一緒に書く: 指数を断る値 (0) は仮数も断る。
            if Answer::rounded(parts.exponent, control).meta & REFUSED != 0 { Answer::REFUSED } else { Answer::rounded(parts.significand, control) }
        }
        Op::Remainder => remainder(false),
        Op::RemainderNearest => remainder(true),
        Op::Examine => Answer::status(examine(Some(a.class()), a.negative())),
        Op::LazyC1 => LazyC1::from_code(u32::from(control)).map(|op| Answer::status(if op.up(Operands { a: a.significand, b: b.significand }) { C1 } else { 0 })).absent(Absent::NotFound, Answer::REFUSED),
    }
}

/// 口の呼び出しの、演算と制御語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 演算の番号。
    pub op: i32,
    /// 制御語。
    pub control: i32,
}

/// 口の呼び出し ([`PARAMS`] の並び) の答え。
///
/// # 契約
/// - 後: 番号 `op` の演算を制御語 `control` で二つの値 (仮数、符号と指数) に施した [`compute`] の答え。知らない番号なら REFUSED @test(float_answers_match_the_reference_instructions)
#[must_use]
pub fn answer(Asked { op, control }: Asked, values: [(i64, i32); 2]) -> Answer {
    let low = |value: i32| {
        let bytes = value.to_le_bytes();
        u16::from_le_bytes([bytes[0], bytes[1]])
    };
    let [a, b] = values.map(|(significand, sign_exponent)| F80 { significand: significand.cast_unsigned(), sign_exponent: low(sign_exponent) });
    match Op::from_number(op.cast_unsigned()) {
        Some(op) => compute(op, low(control), a, b),
        None => Answer::REFUSED,
    }
}
