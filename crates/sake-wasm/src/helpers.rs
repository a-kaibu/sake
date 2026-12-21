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

/// # 契約
/// - 後: `value` のビットをそのまま u32 として
///
/// 篩型で絞らない: ビットはそのまま動く (値は変わるがビットの同一性は篩型には書けない)
#[flux_rs::spec(fn(i32) -> u32)]
const fn u(value: i32) -> u32 {
    value.cast_unsigned()
}

/// # 契約
/// - 後: `value` のビットをそのまま i32 として
///
/// 篩型で絞らない: ビットはそのまま動く (値は変わるがビットの同一性は篩型には書けない)
#[flux_rs::spec(fn(u32) -> i32)]
const fn i(value: u32) -> i32 {
    value.cast_signed()
}

/// 演算の import の引数の数の上限。
pub const MAX_ARGS: usize = 5;
/// 演算の import の結果の数の上限 (掛け算と割り算の 5)。
pub const MAX_RESULTS: usize = 5;

/// どの import の引数と結果も上限 (5) に収まる。
const _: () = {
    assert!(MAX_ARGS == 5 && MAX_RESULTS == 5);
    let mut rest: &[Import] = &Import::ALL;
    while let Some((first, more)) = rest.split_first() {
        let (params, results) = first.arity();
        assert!(params <= 5 && results <= 5);
        rest = more;
    }
};

/// 演算の結果 (先頭の `len` 個)。呼び出しごとに確保しない。
struct Out {
    values: [i32; MAX_RESULTS],
    len: usize,
}

/// # 契約
/// - 後: 結果 `values` を先頭に置いた N 個の結果
///
/// 篩型で絞らない: 結果は型の中の個数で表す (Out は公開しない)
#[flux_rs::spec(fn([i32; N]) -> Out)]
fn out<const N: usize>(values: [i32; N]) -> Out {
    const { assert!(N <= MAX_RESULTS) };
    let mut all = [0; MAX_RESULTS];
    for (slot, value) in all.iter_mut().zip(values) {
        *slot = value;
    }
    Out { values: all, len: N }
}

/// # 契約
/// - 後: (結果, 変えるフラグ, フラグの値) の三つの結果
///
/// 篩型で絞らない: 整数はどの値でも (ビットの列を写すだけ)
#[flux_rs::spec(fn(u32, Update) -> Out)]
fn update(result: u32, update: Update) -> Out {
    out([i(result), i(update.mask()), i(update.value())])
}

/// 演算の import `import` を引数 `args` で呼び、結果を `results` へ書く。
///
/// # 契約
/// - 拒む: メモリのアクセスの import なら `Memory`、引数か結果の数が import の型と違えば `Arity`、幅・シフト・条件・掛け算と割り算の番号が知らない値なら `Code`
/// - 後: 演算の import `import` を sake-cpu の alu と同じ意味で引数 `args` で計算し、結果を `results` へ書く @test(arith_matches_helpers) @test(answer_refuses_other_arities)
/// - 変える: results
/// - 失敗: 何も変えない @test(answer_refuses_other_arities)
///
/// 篩型で絞らない: 引数の切れ端はどの長さでも (数が違えば Arity で拒む)
#[flux_rs::spec(fn(Import, &[i32], &mut [i32]) -> Result<(), BadCall>)]
pub fn call(import: Import, args: &[i32], results: &mut [i32]) -> Result<(), BadCall> {
    let (params, outputs) = import.arity();
    if args.len() != usize::from(params) || results.len() != usize::from(outputs) {
        return Err(BadCall::Arity(import));
    }
    let arg = |at: usize| args.get(at).copied().ok_or(BadCall::Arity(import));
    let width = || width_from(arg(0)?).ok_or(BadCall::Code(import));
    let done: Out = match import {
        Import::Load | Import::Store => return Err(BadCall::Memory(import)),
        Import::Add => {
            let (result, change) = alu::add(width()?, u(arg(1)?), u(arg(2)?), arg(3)? != 0);
            update(result, change)
        }
        Import::Sub => {
            let (result, change) = alu::sub(width()?, u(arg(1)?), u(arg(2)?), arg(3)? != 0);
            update(result, change)
        }
        Import::Logic => {
            let (result, change) = alu::logic(width()?, u(arg(1)?));
            update(result, change)
        }
        Import::Inc => {
            let (result, change) = alu::inc(width()?, u(arg(1)?));
            update(result, change)
        }
        Import::Dec => {
            let (result, change) = alu::dec(width()?, u(arg(1)?));
            update(result, change)
        }
        Import::Neg => {
            let (result, change) = alu::neg(width()?, u(arg(1)?));
            update(result, change)
        }
        Import::Shift => {
            let op = shift_from(arg(0)?).ok_or(BadCall::Code(import))?;
            let width = width_from(arg(1)?).ok_or(BadCall::Code(import))?;
            let (result, change) = alu::shift(op, width, u(arg(2)?), u(arg(3)?), Flags::from_bits(u(arg(4)?)));
            update(result, change)
        }
        Import::DoubleShift => {
            let width = width_from(arg(1)?).ok_or(BadCall::Code(import))?;
            let (result, change) = alu::double_shift(arg(0)? != 0, width, u(arg(2)?), u(arg(3)?), u(arg(4)?));
            update(result, change)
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
                Ok((pair, change)) => out([0, i(pair.low), i(pair.high), i(change.mask()), i(change.value())]),
                Err(error) => out([divide_code(Err(error)), 0, 0, 0, 0]),
            }
        }
        Import::ImulTruncating => {
            let (result, change) = alu::imul_truncating(width_from(arg(0)?).ok_or(BadCall::Code(import))?, u(arg(1)?), u(arg(2)?));
            update(result, change)
        }
        Import::BitScan => {
            let width = width_from(arg(1)?).ok_or(BadCall::Code(import))?;
            let (found, change) = alu::bit_scan(arg(0)? != 0, width, u(arg(2)?));
            out([i32::from(found.is_some()), i(found.unwrap_or(0)), i(change.mask()), i(change.value())])
        }
        Import::BitTest => {
            let change = alu::bit_test(arg(0)? != 0);
            out([i(change.mask()), i(change.value())])
        }
        Import::Cond => {
            let cond = cond_from(arg(0)?).ok_or(BadCall::Code(import))?;
            out([i32::from(cond.holds(Flags::from_bits(u(arg(1)?))))])
        }
        Import::Popped => out([i(Flags::from_bits(u(arg(0)?)).popped(u(arg(1)?)).bits())]),
        Import::Pushed => out([i(Flags::from_bits(u(arg(0)?)).pushed())]),
    };
    let values = done.values.get(..done.len).ok_or(BadCall::Arity(import))?;
    if values.len() != results.len() {
        return Err(BadCall::Arity(import));
    }
    results.copy_from_slice(values);
    Ok(())
}
