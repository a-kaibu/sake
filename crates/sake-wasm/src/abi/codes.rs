//! 生成したコードと受け渡す、幅や演算の番号。

use sake_isa::Operands;
use sake_cpu::alu::{Cond, DivideError, Shift};
use sake_cpu::inst::MulDiv;
use sake_cpu::Width;

/// 幅の番号 (ビット数)。
///
/// # 契約
/// - 後: 幅のビット数 (8・16・32) @flux @test(arith_matches_helpers)
#[must_use]
#[flux_rs::spec(fn(Width) -> i32{v: v == 8 || v == 16 || v == 32})]
pub const fn width_code(width: Width) -> i32 {
    match width {
        Width::W8 => 8,
        Width::W16 => 16,
        Width::W32 => 32,
    }
}

/// 幅の番号から戻す。
///
/// # 契約
/// - 拒む: 8・16・32 でなければ `None`
/// - 後: ビット数 `code` の幅 (width_code の逆) @test(arith_matches_helpers)
#[must_use]
pub(crate) const fn width_from(code: i32) -> Option<Width> {
    match code {
        8 => Some(Width::W8),
        16 => Some(Width::W16),
        32 => Some(Width::W32),
        _ => None,
    }
}

/// シフトの番号 (命令の中の 3 ビットの番号)。
///
/// # 契約
/// - 後: シフトの命令の中の 3 ビットの番号 (SAR は 7、6 は使わない) @flux @test(arith_matches_helpers)
#[must_use]
#[flux_rs::spec(fn(Shift) -> i32{v: 0 <= v && v < 8})]
pub const fn shift_code(shift: Shift) -> i32 {
    match shift {
        Shift::Rol => 0,
        Shift::Ror => 1,
        Shift::Rcl => 2,
        Shift::Rcr => 3,
        Shift::Shl => 4,
        Shift::Shr => 5,
        Shift::Sar => 7,
    }
}

/// シフトの番号から戻す。
///
/// # 契約
/// - 拒む: 0 から 7 でないか 6 なら `None`
/// - 後: 番号 `code` のシフト (shift_code の逆) @test(arith_matches_helpers)
#[must_use]
pub(crate) fn shift_from(code: i32) -> Option<Shift> {
    let bits = u8::try_from(code).ok().filter(|bits| *bits < 8 && *bits != 6)?;
    Some(Shift::from_bits(bits))
}

/// 条件の番号 (命令の中の 4 ビットの番号)。
///
/// # 契約
/// - 後: 条件の命令の中の 4 ビットの番号 @flux @test(arith_matches_helpers)
#[must_use]
#[flux_rs::spec(fn(Cond) -> i32{v: 0 <= v && v < 16})]
pub const fn cond_code(cond: Cond) -> i32 {
    match cond {
        Cond::O => 0,
        Cond::No => 1,
        Cond::B => 2,
        Cond::Ae => 3,
        Cond::E => 4,
        Cond::Ne => 5,
        Cond::Be => 6,
        Cond::A => 7,
        Cond::S => 8,
        Cond::Ns => 9,
        Cond::P => 10,
        Cond::Np => 11,
        Cond::L => 12,
        Cond::Ge => 13,
        Cond::Le => 14,
        Cond::G => 15,
    }
}

/// 条件の番号から戻す。
///
/// # 契約
/// - 拒む: 0 から 15 でなければ `None`
/// - 後: 番号 `code` の条件 (cond_code の逆) @test(arith_matches_helpers)
#[must_use]
pub(crate) fn cond_from(code: i32) -> Option<Cond> {
    u8::try_from(code).ok().filter(|bits| *bits < 16).map(Cond::from_bits)
}

/// 掛け算・割り算の番号。
///
/// # 契約
/// - 後: 掛け算・割り算の番号 (MUL 0、IMUL 1、DIV 2、IDIV 3) @flux @test(arith_matches_helpers)
#[must_use]
#[flux_rs::spec(fn(MulDiv) -> i32{v: 0 <= v && v < 4})]
pub const fn muldiv_code(op: MulDiv) -> i32 {
    match op {
        MulDiv::Mul => 0,
        MulDiv::Imul => 1,
        MulDiv::Div => 2,
        MulDiv::Idiv => 3,
    }
}

/// 掛け算・割り算の番号から戻す。
///
/// # 契約
/// - 拒む: 0 から 3 でなければ `None`
/// - 後: 番号 `code` の掛け算・割り算 (muldiv_code の逆) @test(arith_matches_helpers)
#[must_use]
pub(crate) const fn muldiv_from(code: i32) -> Option<MulDiv> {
    match code {
        0 => Some(MulDiv::Mul),
        1 => Some(MulDiv::Imul),
        2 => Some(MulDiv::Div),
        3 => Some(MulDiv::Idiv),
        _ => None,
    }
}

/// 割り算の結果の番号 (0 は成功)。
///
/// # 契約
/// - 後: 割り算の結果の番号 (成功 0、0 で割った 1、収まらない 2) @flux @test(arith_matches_helpers)
#[must_use]
#[flux_rs::spec(fn(Result<(), DivideError>) -> i32{v: 0 <= v && v < 3})]
pub const fn divide_code(result: Result<(), DivideError>) -> i32 {
    match result {
        Ok(()) => 0,
        Err(DivideError::ByZero) => 1,
        Err(DivideError::Overflow) => 2,
    }
}

/// 割り算の結果の番号から戻す。
///
/// # 契約
/// - 拒む: 0 から 2 でなければ `None`
/// - 後: 番号 `code` の割り算の結果 (divide_code の逆) @test(arith_matches_helpers)
#[must_use]
pub(crate) const fn divide_from(code: i32) -> Option<Result<(), DivideError>> {
    match code {
        0 => Some(Ok(())),
        1 => Some(Err(DivideError::ByZero)),
        2 => Some(Err(DivideError::Overflow)),
        _ => None,
    }
}
