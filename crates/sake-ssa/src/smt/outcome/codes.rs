//! 演算と例外を式の中の番号にする表と、未解釈の関数。

use sake_isa::Fraction;
use sake_cpu::Width;
use sake_cpu::alu::DivideError;
use sake_cpu::inst::Trap;
use sake_cpu::inst::sse::{Convert, Int, Lane, Mix, Shift};
use crate::ir::{Arith, Effect, Float, Vector};

/// 浮動小数点の作用の種類の番号 (違う種類は違う番号、16 ビット)。
///
/// # 契約
/// - 後: 作用の形 (スカラーとパックの演算・整数からの変換 (一つと二つ)・整数への変換・COMIS・シフト)、演算、大きさ、切り捨てか、静かな NaN でも無効か、欄の幅を区別する 16 ビットの番号 @test(outcome_finds_a_wrong_transformation_in_shard_0)
pub(crate) fn float_code(float: Float) -> u32 {
    let size = |size: sake_cpu::ieee::Size| match size {
        sake_cpu::ieee::Size::Single => 0,
        sake_cpu::ieee::Size::Double => 1,
    };
    let arith = |op: Arith| match op {
        Arith::Add => 0,
        Arith::Sub => 1,
        Arith::Mul => 2,
        Arith::Div => 3,
        Arith::Sqrt => 4,
        Arith::Min => 5,
        Arith::Max => 6,
        // 二つの大きさの分を空けた 0x80 からの番号 (パックは 0x40 が立つ)。
        Arith::Compare(predicate) => 0x40 | predicate.number(),
    };
    let shift = |op: Shift| match op {
        Shift::Left => 0,
        Shift::Right => 1,
        Shift::Arithmetic => 2,
    };
    match float {
        Float::Scalar { op, size: s, dst: _, low: _, high: _ } => (arith(op) << 1) | size(s),
        Float::Packed { op, size: s, dst: _, src: _ } => 0x40 | (arith(op) << 1) | size(s),
        Float::FromInt { size: s, dst: _, value: _ } => 0x10 | size(s),
        Float::FromInts { dst: _, values: _ } => 0x18,
        Float::ToInt { size: s, fraction, low: _, high: _ } => 0x20 | (u32::from(fraction == Fraction::Cut) << 1) | size(s),
        Float::ToIntPair { fraction, upper, values: _ } => 0x28 | (u32::from(fraction == Fraction::Cut) << 1) | u32::from(upper),
        Float::CompareFlags { size: s, quiet, a: _, low: _, high: _ } => 0x30 | (u32::from(quiet.raises()) << 1) | size(s),
        Float::Resize { from, dst: _, low: _, high: _ } => 0x38 | size(from),
        Float::Vector { op, dst: _, src: _ } => 0x100 | vector_code(op),
        Float::Shift { op, lane: width, dst: _, count: _ } => 0xA0 | (shift(op) << 2) | lane_code(width),
    }
}

/// 欄の幅の番号。
#[flux_rs::spec(fn(Lane) -> u32{v: v < 4})]
pub(super) const fn lane_code(lane: Lane) -> u32 {
    match lane {
        Lane::B => 0,
        Lane::W => 1,
        Lane::D => 2,
        Lane::Q => 3,
    }
}

/// 128 ビットの演算の番号 (違う演算は違う番号、8 ビット)。
///
/// # 契約
/// - 後: 整数の演算は演算の番号と欄の幅、並べ替え・詰め込みは 0x40 から、変換は 0x60 から @test(vector_codes_tell_every_operation_apart)
pub(super) fn vector_code(op: Vector) -> u32 {
    let size = |size: sake_cpu::ieee::Size| match size {
        sake_cpu::ieee::Size::Single => 0,
        sake_cpu::ieee::Size::Double => 1,
    };
    let int = |op: Int| match op {
        Int::Add => 0,
        Int::Sub => 1,
        Int::AddSigned => 2,
        Int::AddUnsigned => 3,
        Int::SubSigned => 4,
        Int::SubUnsigned => 5,
        Int::Equal => 6,
        Int::Greater => 7,
        Int::MulLow => 8,
        Int::MulHigh => 9,
        Int::MulHighUnsigned => 10,
        Int::Average => 11,
        Int::MinUnsigned => 12,
        Int::MaxUnsigned => 13,
        Int::MinSigned => 14,
        Int::MaxSigned => 15,
    };
    match op {
        Vector::Int(op, lane) => (int(op) << 2) | lane_code(lane),
        Vector::Mix(Mix::UnpackLow(lane)) => 0x40 | lane_code(lane),
        Vector::Mix(Mix::UnpackHigh(lane)) => 0x44 | lane_code(lane),
        Vector::Mix(Mix::PackSigned(lane)) => 0x48 | lane_code(lane),
        Vector::Mix(Mix::PackUnsigned) => 0x4C,
        Vector::Mix(Mix::MulWide) => 0x4D,
        Vector::Mix(Mix::MulAdd) => 0x4E,
        Vector::Mix(Mix::SumAbsDiff) => 0x4F,
        Vector::Convert(Convert::Packed(from)) => 0x60 | size(from),
        Vector::Convert(Convert::IntsToSingles) => 0x62,
        Vector::Convert(Convert::IntsToDoubles) => 0x63,
        Vector::Convert(Convert::SinglesToInts(fraction)) => 0x64 | u32::from(fraction == Fraction::Cut),
        Vector::Convert(Convert::DoublesToInts(fraction)) => 0x66 | u32::from(fraction == Fraction::Cut),
    }
}

/// 128 ビットの演算の未解釈の関数 (名前と値の種類): 成否、結果の四つの欄 (下位から)、後の MXCSR。入力は (種類の番号、一つ目の
/// 四つの欄、二つ目の四つの値、MXCSR)。整数の演算の成否と後の MXCSR は使わず、MXCSR の入力は 0 にする。
pub(super) const VECTOR_FUNCTIONS: [(&str, &str); 6] = [("vok", "Bool"), ("vl0", "(_ BitVec 32)"), ("vl1", "(_ BitVec 32)"), ("vl2", "(_ BitVec 32)"), ("vl3", "(_ BitVec 32)"), ("vmx", "(_ BitVec 32)")];

/// 浮動小数点の作用の未解釈の関数 (名前と値の種類): 成否、結果の下位と上位の欄、後の MXCSR。入力は
/// (種類の番号、一つ目のオペランドの下位二つの欄、二つ目のオペランドの二つの値、MXCSR)。
pub(super) const FLOAT_FUNCTIONS: [(&str, &str); 4] = [("fok", "Bool"), ("flo", "(_ BitVec 32)"), ("fhi", "(_ BitVec 32)"), ("fmx", "(_ BitVec 32)")];

/// 失敗した作用の種類の番号。
pub(super) fn access_code(effect: Effect) -> u32 {
    let width = |width: Width| match width {
        Width::W8 => 1,
        Width::W16 => 2,
        Width::W32 => 3,
    };
    match effect {
        Effect::Load { width: w, .. } => width(w),
        Effect::Store { width: w, .. } => 4 | width(w),
        Effect::LoadWide { span, .. } => 32 | span.bytes(),
        Effect::StoreWide { chunk, .. } => 64 | chunk.span().bytes(),
        Effect::Trap { trap, .. } => 8 | (trap_number(trap) << 16),
        Effect::Float(float) => 16 | (float_code(float) << 16),
        Effect::X87Wait => 128,
        Effect::X87(_) => 256,
        Effect::LoadLane { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr => 0,
    }
}

/// x87 の命令の計算の未解釈の関数 (名前と値の種類): 成否、後の状態、返す値、書くか、書く値の 32 ビットの欄 (下位から三つ)。入力は (命令の
/// 番地、前の状態、読んだ値の三つの欄、メモリの相手の実効アドレス、EFLAGS)。
pub(super) const X87_FUNCTIONS: [(&str, &str); 7] = [("xok", "Bool"), ("xst", "(_ BitVec 32)"), ("xval", "(_ BitVec 32)"), ("xw", "Bool"), ("xl0", "(_ BitVec 32)"), ("xl1", "(_ BitVec 32)"), ("xl2", "(_ BitVec 32)")];

/// 例外の番号 (違う例外は違う番号)。
pub(super) fn trap_number(trap: Trap) -> u32 {
    match trap {
        Trap::DivideError(DivideError::ByZero) => 1,
        Trap::DivideError(DivideError::Overflow) => 2,
        Trap::InvalidOpcode => 3,
        Trap::Privileged => 4,
        Trap::TooLong => 5,
        Trap::Breakpoint => 6,
        Trap::Overflow => 7,
        Trap::SingleStep => 8,
        Trap::Interrupt(vector) => 0x100 | u32::from(vector),
        Trap::FloatError(pending) => 0x200 | u32::from(pending.bits()),
        Trap::SimdError(raised) => 0x300 | u32::from(raised.bits()),
        Trap::Protection => 9,
        Trap::Int1 => 10,
    }
}
