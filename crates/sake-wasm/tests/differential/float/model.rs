//! x87 の演算の命令と、参照する答え。

use sake_isa::Operands;
use proptest::prelude::*;
use sake_cpu::f80::{Class, F80, Integer};
use sake_cpu::fpu::{C1, LazyC1};
use sake_cpu::{Cpu, Reg};
use sake_wasm::float::{Answer, Op, REFUSED, STATUS, STATUS_SHIFT};
use crate::harness::{CODE, DATA, Ram};

/// 命令がメモリの相手に使う番地 (ESP - 16)。
pub(super) const MEMORY: u32 = DATA + 0x1000 - 16;

/// 計算 `op` をする x87 の命令 (値は ST0 と ST1、メモリの相手は [esp-16])。遅延した C1 は一つの命令ではない。
pub(super) fn instruction(op: Op) -> Option<&'static [u8]> {
    Some(match op {
        Op::Add => &[0xD8, 0xC1],
        Op::Sub => &[0xD8, 0xE1],
        Op::Mul => &[0xD8, 0xC9],
        Op::Div => &[0xD8, 0xF1],
        Op::Sqrt => &[0xD9, 0xFA],
        Op::Round => &[0xD9, 0xFC],
        Op::Compare => &[0xD8, 0xD1],
        Op::CompareQuiet => &[0xDD, 0xE1],
        Op::FromSingle => &[0xD9, 0x44, 0x24, 0xF0],
        Op::FromDouble => &[0xDD, 0x44, 0x24, 0xF0],
        Op::FromShort => &[0xDF, 0x44, 0x24, 0xF0],
        Op::FromWord => &[0xDB, 0x44, 0x24, 0xF0],
        Op::FromInteger => &[0xDF, 0x6C, 0x24, 0xF0],
        Op::ToSingle => &[0xD9, 0x54, 0x24, 0xF0],
        Op::ToDouble => &[0xDD, 0x54, 0x24, 0xF0],
        Op::ToInteger(Integer::I16) => &[0xDF, 0x54, 0x24, 0xF0],
        Op::ToInteger(Integer::I32) => &[0xDB, 0x54, 0x24, 0xF0],
        Op::ToInteger(Integer::I64) => &[0xDF, 0x7C, 0x24, 0xF0],
        Op::Truncate(Integer::I16) => &[0xDF, 0x4C, 0x24, 0xF0],
        Op::Truncate(Integer::I32) => &[0xDB, 0x4C, 0x24, 0xF0],
        Op::Truncate(Integer::I64) => &[0xDD, 0x4C, 0x24, 0xF0],
        Op::Scale => &[0xD9, 0xFD],
        Op::Exp2Minus1 => &[0xD9, 0xF0],
        Op::Log2 => &[0xD9, 0xF1],
        Op::Log2Plus1 => &[0xD9, 0xF9],
        Op::Atan => &[0xD9, 0xF3],
        Op::Sin => &[0xD9, 0xFE],
        Op::Cos => &[0xD9, 0xFF],
        Op::Tan => &[0xD9, 0xF2],
        Op::Exponent | Op::Significand => &[0xD9, 0xF4],
        Op::Remainder => &[0xD9, 0xF8],
        Op::RemainderNearest => &[0xD9, 0xF5],
        Op::Examine => &[0xD9, 0xE5],
        Op::LazyC1 => return None,
    })
}

/// 計算がメモリに読み書きするバイト数 (レジスタだけなら `None`) と、書くか。
pub(super) fn memory(op: Op) -> Option<(usize, bool)> {
    match op {
        Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Sqrt | Op::Round | Op::Compare | Op::CompareQuiet | Op::Scale | Op::Exp2Minus1 | Op::Log2 | Op::Log2Plus1 | Op::Atan | Op::Sin | Op::Cos | Op::Tan | Op::Exponent | Op::Significand | Op::Remainder | Op::RemainderNearest | Op::Examine | Op::LazyC1 => None,
        Op::FromShort => Some((2, false)),
        Op::FromSingle | Op::FromWord => Some((4, false)),
        Op::FromDouble | Op::FromInteger => Some((8, false)),
        Op::ToInteger(Integer::I16) | Op::Truncate(Integer::I16) => Some((2, true)),
        Op::ToSingle | Op::ToInteger(Integer::I32) | Op::Truncate(Integer::I32) => Some((4, true)),
        Op::ToDouble | Op::ToInteger(Integer::I64) | Op::Truncate(Integer::I64) => Some((8, true)),
    }
}

/// 参照実行器が、下位桁あふれの他の例外を隠した制御語 `control` (下位桁あふれは `control` のとおり) で計算 `op` の命令を一つ実行した答え (値は使う幅だけ)。
pub(super) fn reference(op: Op, control: u16, a: F80, b: F80) -> Answer {
    let at = usize::try_from(MEMORY.checked_sub(CODE).unwrap()).unwrap();
    let mut ram = Ram::new(false);
    let Some(code) = instruction(op) else {
        // 制御語の代わりに演算の番号、二つの値の仮数に倍精度のビット。
        let lazy = LazyC1::from_code(u32::from(control));
        return lazy.map_or(Answer { value: 0, meta: REFUSED }, |lazy| Answer { value: 0, meta: if lazy.up(Operands { a: a.significand, b: b.significand }) { u32::from(C1) << STATUS_SHIFT } else { 0 } });
    };
    ram.bytes[..code.len()].copy_from_slice(code);
    let mut cpu = Cpu::new(CODE);
    cpu.set_reg(Reg::Esp, MEMORY.checked_add(16).unwrap());
    cpu.fpu.set_control(control | 0x2F);
    let loads = matches!(memory(op), Some((_, false)));
    if loads {
        ram.bytes[at..at.checked_add(8).unwrap()].copy_from_slice(&a.significand.to_le_bytes());
    } else {
        cpu.fpu.push(b);
        cpu.fpu.push(a);
    }
    let ran = sake_cpu::exec::run(&mut cpu, &mut ram, None, 1);
    assert_eq!(ran.steps, 1, "{op:?}: {ran:?}");
    let status = cpu.fpu.status();
    let nan = |value: F80| matches!(value.class(), Class::Quiet | Class::Signaling | Class::Unsupported);
    let beyond_one = (a.sign_exponent & 0x7FFF, a.significand) > (0x3FFF, 1 << 63) && a.sign_exponent & 0x7FFF != 0x7FFF;
    // 命令が結果か条件の符号の一部を書かない値: F2XM1 の 1 を越える大きさ、三角関数の範囲の外 (C2)、NaN の余り。NaN の正接は、
    // 1 の代わりに NaN を積む。
    let unwritten = (op == Op::Exp2Minus1 && beyond_one)
        || (matches!(op, Op::Sin | Op::Cos | Op::Tan) && status & 0x400 != 0)
        || (op == Op::Tan && nan(a))
        || (matches!(op, Op::Remainder | Op::RemainderNearest) && (nan(a) || nan(b)));
    if status & 0x1F != 0 || unwritten {
        return Answer { value: 0, meta: REFUSED };
    }
    let shown = u32::from(status & STATUS) << STATUS_SHIFT;
    if let Some((len, true)) = memory(op) {
        let mut bytes = [0u8; 8];
        bytes[..len].copy_from_slice(&ram.bytes[at..at.checked_add(len).unwrap()]);
        return Answer { value: u64::from_le_bytes(bytes), meta: shown };
    }
    if matches!(op, Op::Compare | Op::CompareQuiet | Op::Examine) {
        return Answer { value: 0, meta: shown };
    }
    // FPTAN は 1 を、FXTRACT は仮数を、結果の上に積む。
    let F80 { significand, sign_exponent } = cpu.fpu.st(u8::from(matches!(op, Op::Tan | Op::Exponent))).unwrap();
    Answer { value: significand, meta: shown | u32::from(sign_exponent) }
}

/// 80 ビットの値: 任意のビット、倍精度・単精度の範囲の境の近く、小さな整数と半端、特別な値。
pub(super) fn number() -> impl Strategy<Value = F80> {
    prop_oneof![
        3 => (any::<u64>(), 0x3FC0u16..0x4040, any::<bool>()).prop_map(|(bits, exponent, negative)| F80 { significand: bits | 1 << 63, sign_exponent: exponent | if negative { 0x8000 } else { 0 } }),
        2 => any::<f64>().prop_map(|value| F80::from_f64_bits(value.to_bits()).value),
        2 => (-70_000i64..70_000, 0u16..3).prop_map(|(value, halves)| {
            let whole = F80::from_i64(value);
            F80 { sign_exponent: if value == 0 { whole.sign_exponent } else { whole.sign_exponent.wrapping_sub(halves) }, ..whole }
        }),
        1 => (any::<u64>(), any::<u16>()).prop_map(|(significand, sign_exponent)| F80 { significand, sign_exponent }),
        1 => (any::<u64>(), prop::sample::select(vec![0u16, 1, 0x3C00, 0x3C01, 0x3F80, 0x3F81, 0x407E, 0x407F, 0x43FE, 0x43FF, 0x7FFE, 0x7FFF, 0x8000, 0xFFFF]))
            .prop_map(|(bits, sign_exponent)| F80 { significand: bits | 1 << 63, sign_exponent }),
        1 => prop::sample::select(vec![F80::ZERO, F80::ONE, F80::INDEFINITE, F80 { significand: 1 << 63, sign_exponent: 0x7FFF }, F80 { significand: 1, sign_exponent: 0 }]),
    ]
}
