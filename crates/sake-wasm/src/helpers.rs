//! 演算の import のホスト側: 生成したコードが呼ぶ演算を、sake-cpu の `alu` で答える。
//!
//! ホスト (試験の Wasm 実行器、Node のホスト) は、メモリのアクセス ([`Import::Load`]・
//! [`Import::Store`]) を自分のメモリで答え、それ以外の import をここへ渡す。

use sake_cpu::alu::{self, Update};
use sake_cpu::inst::MulDiv;
use sake_cpu::Flags;

use crate::abi::{Import, cond_from, divide_code, muldiv_from, shift_from, width_from};

/// import の呼び出しが約束に合わない (生成したコードの誤り)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadCall {
    /// メモリのアクセスの import はホストが答える。
    Memory(Import),
    /// 引数か結果の数が import の型と違う。
    Arity(Import),
    /// 番号 (幅・シフト・条件・掛け算と割り算) が知らない値。
    Code(Import),
}

const fn u(value: i32) -> u32 {
    value.cast_unsigned()
}

const fn i(value: u32) -> i32 {
    value.cast_signed()
}

fn update(result: u32, update: Update) -> [i32; 3] {
    [i(result), i(update.mask()), i(update.value())]
}

/// 演算の import `import` を引数 `args` で呼び、結果を `results` へ書く。
pub fn call(import: Import, args: &[i32], results: &mut [i32]) -> Result<(), BadCall> {
    let (params, outputs) = import.arity();
    if args.len() != usize::from(params) || results.len() != usize::from(outputs) {
        return Err(BadCall::Arity(import));
    }
    let arg = |at: usize| args.get(at).copied().ok_or(BadCall::Arity(import));
    let width = || width_from(arg(0)?).ok_or(BadCall::Code(import));
    let out: Vec<i32> = match import {
        Import::Load | Import::Store => return Err(BadCall::Memory(import)),
        Import::Add => {
            let (result, change) = alu::add(width()?, u(arg(1)?), u(arg(2)?), arg(3)? != 0);
            update(result, change).to_vec()
        }
        Import::Sub => {
            let (result, change) = alu::sub(width()?, u(arg(1)?), u(arg(2)?), arg(3)? != 0);
            update(result, change).to_vec()
        }
        Import::Logic => {
            let (result, change) = alu::logic(width()?, u(arg(1)?));
            update(result, change).to_vec()
        }
        Import::Inc => {
            let (result, change) = alu::inc(width()?, u(arg(1)?));
            update(result, change).to_vec()
        }
        Import::Dec => {
            let (result, change) = alu::dec(width()?, u(arg(1)?));
            update(result, change).to_vec()
        }
        Import::Neg => {
            let (result, change) = alu::neg(width()?, u(arg(1)?));
            update(result, change).to_vec()
        }
        Import::Shift => {
            let op = shift_from(arg(0)?).ok_or(BadCall::Code(import))?;
            let width = width_from(arg(1)?).ok_or(BadCall::Code(import))?;
            let (result, change) = alu::shift(op, width, u(arg(2)?), u(arg(3)?), Flags::from_bits(u(arg(4)?)));
            update(result, change).to_vec()
        }
        Import::DoubleShift => {
            let width = width_from(arg(1)?).ok_or(BadCall::Code(import))?;
            let (result, change) = alu::double_shift(arg(0)? != 0, width, u(arg(2)?), u(arg(3)?), u(arg(4)?));
            update(result, change).to_vec()
        }
        Import::MulDiv => {
            let op = muldiv_from(arg(0)?).ok_or(BadCall::Code(import))?;
            let width = width_from(arg(1)?).ok_or(BadCall::Code(import))?;
            let (low, high, src) = (u(arg(2)?), u(arg(3)?), u(arg(4)?));
            let done = match op {
                MulDiv::Mul => Ok(alu::mul(width, low, src)),
                MulDiv::Imul => Ok(alu::imul(width, low, src)),
                MulDiv::Div => alu::div(width, low, high, src),
                MulDiv::Idiv => alu::idiv(width, low, high, src),
            };
            match done {
                Ok((pair, change)) => vec![0, i(pair.low), i(pair.high), i(change.mask()), i(change.value())],
                Err(error) => vec![divide_code(Err(error)), 0, 0, 0, 0],
            }
        }
        Import::ImulTruncating => {
            let (result, change) = alu::imul_truncating(width_from(arg(0)?).ok_or(BadCall::Code(import))?, u(arg(1)?), u(arg(2)?));
            update(result, change).to_vec()
        }
        Import::BitScan => {
            let width = width_from(arg(1)?).ok_or(BadCall::Code(import))?;
            let (found, change) = alu::bit_scan(arg(0)? != 0, width, u(arg(2)?));
            vec![i32::from(found.is_some()), i(found.unwrap_or(0)), i(change.mask()), i(change.value())]
        }
        Import::BitTest => {
            let change = alu::bit_test(arg(0)? != 0);
            vec![i(change.mask()), i(change.value())]
        }
        Import::Cond => {
            let cond = cond_from(arg(0)?).ok_or(BadCall::Code(import))?;
            vec![i32::from(cond.holds(Flags::from_bits(u(arg(1)?))))]
        }
        Import::Popped => vec![i(Flags::from_bits(u(arg(0)?)).popped(u(arg(1)?)).bits())],
        Import::Pushed => vec![i(Flags::from_bits(u(arg(0)?)).pushed())],
    };
    if out.len() != results.len() {
        return Err(BadCall::Arity(import));
    }
    results.copy_from_slice(&out);
    Ok(())
}
