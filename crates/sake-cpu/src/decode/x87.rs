//! x87 の命令 (D8 から DF) の解読。
//!
//! Intel SDM が定めない番号 (予約) は、実機と同じく定義されていない命令 (#UD、[`DecodeError::Invalid`]) とする
//! (x86-oracle の reserved_x87_encodings_raise_invalid_opcode が実機で確かめる。0x66 つきも同じ)。広く知られた別名 (DC D0+i = FCOM、DF D0+i = FSTP など) は
//! 本来の命令として読む。

use crate::f80::{Function, Integer, Math};
use crate::inst::Op;
use crate::inst::x87::{Arith, Constant, Layout, MoveIf, Operand, Real, StatusTo, Unary, X87};
use crate::state::RegBits;

use super::{Cursor, DecodeError, Prefixes, Rm, modrm};

/// D8 から DF の命令を読む (`opcode` は読み終えている)。
///
/// # 契約
/// - 前: `cur` は接頭辞と番号 `opcode` を読み終えた位置 @caller、`opcode` は D8 から DF @flux
/// - 拒む: ModRM を読めなければ `u8` と同じ誤り、予約の番号は `Invalid`
/// - 後: x87 の命令の意味 (メモリの形か、レジスタの形)
/// - 変える: cur.at, cur.stack_based
/// - 失敗: 変えうる cur.at, cur.stack_based — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, opcode: u8{v: 216 <= v && v <= 223}) -> Result<Op, DecodeError>[#ok]
    ensures cur: Cursor[len, #out], at <= out, ok => at < out)]
#[inline(never)]
pub(super) fn x87(cur: &mut Cursor<'_>, prefixes: &Prefixes, opcode: u8) -> Result<Op, DecodeError> {
    let (reg, rm) = modrm(cur, prefixes)?;
    Ok(Op::X87(match rm {
        Rm::Mem(mem) => memory(opcode, reg, mem, if prefixes.narrow { Layout::Bits16 } else { Layout::Bits32 })?,
        Rm::Reg(i) => register(opcode, reg, i)?,
    }))
}

/// 演算か比べる命令 (reg の欄 0 から 7) の、メモリの相手の形。
///
/// # 契約
/// - 後: reg の欄 `reg` が演算なら `src` を相手とする演算、比べる命令 (2・3) なら `src` と比べ、3 なら一つ下ろす命令
const fn arith_or_compare(reg: RegBits, src: Operand) -> X87 {
    match Arith::from_bits(reg) {
        Some(op) => X87::Arith { op, src },
        None => X87::Compare { src, pops: reg % 2, unordered: false },
    }
}

/// # 契約
/// - 前: `opcode` は D8 から DF、`reg` は 0 から 7 @flux
/// - 拒む: 予約の番号は `Invalid`
/// - 後: 番号 `opcode` と reg の欄 `reg` のメモリ `mem` を相手とする x87 の命令 (環境と状態の出し入れの形は `layout`) @test(sake-cpu::iced any_bytes_agree_with_iced)
#[flux_rs::spec(fn(opcode: u8{v: 216 <= v && v <= 223}, reg: RegBits, mem: crate::inst::MemRef, layout: Layout) -> Result<X87, DecodeError>)]
pub fn memory(opcode: u8, reg: RegBits, mem: crate::inst::MemRef, layout: Layout) -> Result<X87, DecodeError> {
    let real = |real| Operand::Real(mem, real);
    let int = |integer| Operand::Int(mem, integer);
    let store = |dst, pop, truncate| X87::Store { dst, pop, truncate };
    Ok(match (opcode, reg) {
        (0xD8, _) => arith_or_compare(reg, real(Real::F32)),
        (0xDA, _) => arith_or_compare(reg, int(Integer::I32)),
        (0xDC, _) => arith_or_compare(reg, real(Real::F64)),
        (0xDE, _) => arith_or_compare(reg, int(Integer::I16)),
        (0xD9, 0) => X87::Load(real(Real::F32)),
        (0xD9, 2) => store(real(Real::F32), false, false),
        (0xD9, 3) => store(real(Real::F32), true, false),
        (0xD9, 4) => X87::LoadEnv(mem, layout),
        (0xD9, 5) => X87::LoadControl(mem),
        (0xD9, 6) => X87::StoreEnv(mem, layout),
        (0xD9, 7) => X87::StoreControl(mem),
        (0xDB, 0) => X87::Load(int(Integer::I32)),
        (0xDB, 1) => store(int(Integer::I32), true, true),
        (0xDB, 2) => store(int(Integer::I32), false, false),
        (0xDB, 3) => store(int(Integer::I32), true, false),
        (0xDB, 5) => X87::Load(real(Real::F80)),
        (0xDB, 7) => store(real(Real::F80), true, false),
        (0xDD, 0) => X87::Load(real(Real::F64)),
        (0xDD, 1) => store(int(Integer::I64), true, true),
        (0xDD, 2) => store(real(Real::F64), false, false),
        (0xDD, 3) => store(real(Real::F64), true, false),
        (0xDD, 4) => X87::Restore(mem, layout),
        (0xDD, 6) => X87::Save(mem, layout),
        (0xDD, 7) => X87::StoreStatus(StatusTo::Mem(mem)),
        (0xDF, 0) => X87::Load(int(Integer::I16)),
        (0xDF, 1) => store(int(Integer::I16), true, true),
        (0xDF, 2) => store(int(Integer::I16), false, false),
        (0xDF, 3) => store(int(Integer::I16), true, false),
        (0xDF, 4) => X87::Load(Operand::Bcd(mem)),
        (0xDF, 5) => X87::Load(int(Integer::I64)),
        (0xDF, 6) => store(Operand::Bcd(mem), true, false),
        (0xDF, 7) => store(int(Integer::I64), true, false),
        // 予約 (D9 /1、DB /4・/6、DD /5)。
        _ => return Err(DecodeError::Invalid),
    })
}

/// # 契約
/// - 前: `opcode` は D8 から DF、`reg` と `i` は 0 から 7 @flux
/// - 拒む: 扱わない形と予約の番号は `Invalid`
/// - 後: 番号 `opcode`、reg の欄 `reg`、ST(`i`) を相手とする x87 の命令 @test(sake-cpu::iced any_bytes_agree_with_iced)
#[flux_rs::spec(fn(opcode: u8{v: 216 <= v && v <= 223}, reg: RegBits, i: RegBits) -> Result<X87, DecodeError>)]
pub fn register(opcode: u8, reg: RegBits, i: RegBits) -> Result<X87, DecodeError> {
    let st = Operand::St(i);
    let compare = |pops, unordered| X87::Compare { src: st, pops, unordered };
    let store = |pop| X87::Store { dst: st, pop, truncate: false };
    let move_if = |cond| X87::MoveIf { cond, src: i };
    Ok(match (opcode, reg) {
        (0xD8 | 0xDC, 2) => compare(0, false),
        (0xD8 | 0xDC, 3) | (0xDE, 2) => compare(1, false),
        (0xD8, _) => match Arith::from_bits(reg) {
            Some(op) => X87::Arith { op, src: st },
            None => return Err(DecodeError::Invalid),
        },
        (0xDC | 0xDE, _) => match Arith::from_bits(reg) {
            Some(op) => X87::ArithTo { op: op.reversed(), dst: i, pop: opcode == 0xDE },
            None => match (opcode, i) {
                (0xDE, 1) => compare(2, false),
                _ => return Err(DecodeError::Invalid),
            },
        },
        (0xD9, 0) => X87::Load(st),
        (0xD9 | 0xDD | 0xDF, 1) => X87::Exchange(i),
        (0xD9, 3) => X87::StorePopQuiet(i),
        (0xDF, 2 | 3) | (0xDD, 3) => store(true),
        (0xD9, _) => d9(reg, i)?,
        (0xDA, 0) => move_if(MoveIf::Below),
        (0xDA, 1) => move_if(MoveIf::Equal),
        (0xDA, 2) => move_if(MoveIf::BelowEqual),
        (0xDA, 3) => move_if(MoveIf::Unordered),
        (0xDA, 5) if i == 1 => compare(2, true),
        (0xDB, 0) => move_if(MoveIf::NotBelow),
        (0xDB, 1) => move_if(MoveIf::NotEqual),
        (0xDB, 2) => move_if(MoveIf::NotBelowEqual),
        (0xDB, 3) => move_if(MoveIf::NotUnordered),
        (0xDB, 4) => match i {
            0 | 1 | 4 => X87::Legacy,
            2 => X87::ClearExceptions,
            3 => X87::Init,
            _ => return Err(DecodeError::Invalid),
        },
        (0xDB, 5) => X87::CompareFlags { src: i, pop: false, unordered: true },
        (0xDB, 6) => X87::CompareFlags { src: i, pop: false, unordered: false },
        (0xDD, 0) => X87::Free { reg: i, pop: false },
        (0xDD, 2) => store(false),
        (0xDD, 4) => compare(0, true),
        (0xDD, 5) => compare(1, true),
        (0xDF, 0) => X87::Free { reg: i, pop: true },
        (0xDF, 4) if i == 0 => X87::StoreStatus(StatusTo::Ax),
        (0xDF, 5) => X87::CompareFlags { src: i, pop: true, unordered: true },
        (0xDF, 6) => X87::CompareFlags { src: i, pop: true, unordered: false },
        _ => return Err(DecodeError::Invalid),
    })
}

/// D9 の、レジスタの形のうち reg の欄が 2 と 4 から 7 のもの (ModRM の下位 3 ビットが命令を決める)。
///
/// # 契約
/// - 前: `reg` は 2 か 4 から 7、`i` は 0 から 7 @flux
/// - 拒む: 予約の番号は `Invalid`
/// - 後: D9 のレジスタの形のうち reg の欄が 2 と 4 から 7 の命令 (ModRM の下位 3 ビット `i` が決める)
#[flux_rs::spec(fn(reg: u8{v: v < 8 && v != 0 && v != 1 && v != 3}, i: RegBits) -> Result<X87, DecodeError>)]
const fn d9(reg: RegBits, i: RegBits) -> Result<X87, DecodeError> {
    Ok(match (reg, i) {
        (2, 0) => X87::Nop,
        (4, 0) => X87::Unary(Unary::Negate),
        (4, 1) => X87::Unary(Unary::Abs),
        (4, 4) => X87::Test,
        (4, 5) => X87::Examine,
        (5, 0) => X87::Constant(Constant::One),
        (5, 1) => X87::Constant(Constant::Log2Ten),
        (5, 2) => X87::Constant(Constant::Log2E),
        (5, 3) => X87::Constant(Constant::Pi),
        (5, 4) => X87::Constant(Constant::Log10Two),
        (5, 5) => X87::Constant(Constant::Ln2),
        (5, 6) => X87::Constant(Constant::Zero),
        (6, 6) => X87::DecrementTop,
        (6, 7) => X87::IncrementTop,
        (6, 0) => X87::Math(Math::Exp2Minus1),
        (6, 1) => X87::Math(Math::Log2),
        (6, 2) => X87::Trig(Function::Tan),
        (6, 3) => X87::Math(Math::Atan),
        (6, 4) => X87::Extract,
        (6, 5) => X87::Remainder { nearest: true },
        (7, 0) => X87::Remainder { nearest: false },
        (7, 1) => X87::Math(Math::Log2Plus1),
        (7, 5) => X87::Scale,
        (7, 2) => X87::Unary(Unary::Sqrt),
        (7, 3) => X87::Trig(Function::SinCos),
        (7, 4) => X87::Unary(Unary::Round),
        (7, 6) => X87::Trig(Function::Sin),
        (7, 7) => X87::Trig(Function::Cos),
        // 予約。
        _ => return Err(DecodeError::Invalid),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// reg の欄 2 (FCOM) と 3 (FCOMP) は比べる命令で、3 だけが一つ下ろす。他の欄は演算。
    #[test]
    fn compare_fields_pop_only_for_the_odd_number() {
        let src = Operand::St(5);
        for reg in 0..8u8 {
            let decoded = arith_or_compare(reg, src);
            match reg {
                2 => assert_eq!(decoded, X87::Compare { src, pops: 0, unordered: false }),
                3 => assert_eq!(decoded, X87::Compare { src, pops: 1, unordered: false }),
                _ => assert!(matches!(decoded, X87::Arith { src: found, .. } if found == src), "{reg}: {decoded:?}"),
            }
        }
    }
}
