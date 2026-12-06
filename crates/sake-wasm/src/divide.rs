//! 64 ビットを 32 ビットで割る値 ([`Node::Wide`](sake_ssa::ir::Node::Wide)) の Wasm (最適化の段と、遅延したフラグの
//! 式 ([`crate::chain`]) で同じ形)。
//!
//! 最適化の段は本筋の値を時の順に計算するので、割り算の値は #DE の作用より先に計算されることがある。ここで積む
//! Wasm は #DE になる入力でも止まらない (sake-lint `wasm-divisions-guarded`)。

use sake_ssa::ir::{Value, Wide};
use wasm_encoder::Instruction;

/// 割り算の Wasm を積む所: 値 (局所変数か式) と命令を積める。
pub(crate) trait Stack {
    /// 値 `value` を積む。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 値 `value` を積む命令を足す
    /// - 変える: self
    fn value(&mut self, value: Value);

    /// 命令 `instruction` を積む。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 命令 `instruction` を足す
    /// - 変える: self
    fn op(&mut self, instruction: Instruction<'static>);
}

/// i64 の被除数を i32 の除数で割る Wasm の割り算の種類 ([`divide`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Division {
    /// 符号なしの商 (i64.div_u)。
    QuotientU,
    /// 符号なしの余り (i64.rem_u)。
    RemainderU,
    /// 符号つきの商 (i64.div_s)。
    QuotientS,
    /// 符号つきの余り (i64.rem_s)。
    RemainderS,
}

/// 64 ビットの被除数 `hi:lo` (i64) を積む。
///
/// # 契約
/// - 前: なし
/// - 後: `hi:lo` の i64 を積む命令を足す
/// - 変える: stack
fn dividend<S: Stack>(stack: &mut S, hi: Value, lo: Value) {
    stack.value(hi);
    stack.op(Instruction::I64ExtendI32U);
    stack.op(Instruction::I64Const(32));
    stack.op(Instruction::I64Shl);
    stack.value(lo);
    stack.op(Instruction::I64ExtendI32U);
    stack.op(Instruction::I64Or);
}

/// スタックの上の i64 の被除数を、除数 `divisor` (i32) で `division` の Wasm の割り算で割る。Wasm の割り算は
/// 0 で割ると止まり、i64.div_s は -2^63 を -1 で割っても止まるので、除数がそれらの値なら 1 に替えて割る
/// (#DE になる入力の商と余りは、#DE の作用が先に抜けるので使われない。符号つきの商の -1 は
/// [`signed_quotient`] が別の枝で求める)。Wasm の割り算の命令はここでだけ積む (sake-lint
/// `wasm-divisions-guarded`)。
///
/// # 契約
/// - 前: なし
/// - 後: スタックの上の i64 を、止まらない形に替えた除数で割った i64 を積む命令を足す @test(divisions_in_optimized_blocks_match_the_reference)
/// - 変える: stack
fn divide<S: Stack>(stack: &mut S, division: Division, divisor: Value) {
    let (extend, guard_minus_one, instruction) = match division {
        Division::QuotientU => (Instruction::I64ExtendI32U, false, Instruction::I64DivU),
        Division::RemainderU => (Instruction::I64ExtendI32U, false, Instruction::I64RemU),
        // i64.rem_s は -2^63 を -1 で割っても止まらず 0 を返す。
        Division::RemainderS => (Instruction::I64ExtendI32S, false, Instruction::I64RemS),
        Division::QuotientS => (Instruction::I64ExtendI32S, true, Instruction::I64DivS),
    };
    stack.value(divisor);
    stack.op(extend);
    stack.op(Instruction::I64Const(1));
    stack.value(divisor);
    if guard_minus_one {
        // d + 1 >=u 2 は、d が 0 でも -1 でもないこと。
        stack.op(Instruction::I32Const(1));
        stack.op(Instruction::I32Add);
        stack.op(Instruction::I32Const(2));
        stack.op(Instruction::I32GeU);
    }
    stack.op(Instruction::Select);
    stack.op(instruction);
}

/// 符号つきの商 (i64、Wasm で止まらない形): 除数が -1 なら被除数の符号を反転した値 (-2^63 はそのまま)、
/// 他は 0 を 1 にした除数で割った商。
///
/// # 契約
/// - 前: なし
/// - 後: 除数が 0 でなければ `hi:lo` を除数で割った 64 ビットの商 (2^64 を法とする) を積む命令を足す
/// - 変える: stack
fn signed_quotient<S: Stack>(stack: &mut S, hi: Value, lo: Value, divisor: Value) {
    stack.op(Instruction::I64Const(0));
    dividend(stack, hi, lo);
    stack.op(Instruction::I64Sub);
    // 除数が -1 のときは上の枝を選ぶが、Wasm の select は両方の枝を計算するので、割る枝も止まらない形で割る。
    dividend(stack, hi, lo);
    divide(stack, Division::QuotientS, divisor);
    stack.value(divisor);
    stack.op(Instruction::I32Const(-1));
    stack.op(Instruction::I32Eq);
    stack.op(Instruction::Select);
}

/// 64 ビットを 32 ビットで割る演算 `op` の値を積む ([`Wide::apply`] と、#DE にならない入力で同じ値。
/// 商が収まらないかは全ての入力で同じ値)。
///
/// # 契約
/// - 前: なし
/// - 後: 演算 `op` の値を積む命令を足す (Wasm の割り算は止まらない) @test(divisions_in_optimized_blocks_match_the_reference)
/// - 変える: stack
pub(crate) fn wide<S: Stack>(stack: &mut S, op: Wide, hi: Value, lo: Value, divisor: Value) {
    match op {
        Wide::DivU | Wide::RemU => {
            dividend(stack, hi, lo);
            divide(stack, if op == Wide::DivU { Division::QuotientU } else { Division::RemainderU }, divisor);
            stack.op(Instruction::I32WrapI64);
        }
        Wide::DivS => {
            signed_quotient(stack, hi, lo, divisor);
            stack.op(Instruction::I32WrapI64);
        }
        Wide::RemS => {
            dividend(stack, hi, lo);
            divide(stack, Division::RemainderS, divisor);
            stack.op(Instruction::I32WrapI64);
        }
        // 符号なしの商は、上位が除数より小さければ収まる。
        Wide::OverU => {
            stack.value(hi);
            stack.value(divisor);
            stack.op(Instruction::I32GeU);
            stack.value(divisor);
            stack.op(Instruction::I32Const(0));
            stack.op(Instruction::I32Ne);
            stack.op(Instruction::I32And);
        }
        // 符号つきの商 q は、q + 2^31 が 32 ビットの符号なしに収まれば収まる。
        Wide::OverS => {
            signed_quotient(stack, hi, lo, divisor);
            stack.op(Instruction::I64Const(0x8000_0000));
            stack.op(Instruction::I64Add);
            stack.op(Instruction::I64Const(0xFFFF_FFFF));
            stack.op(Instruction::I64GtU);
            stack.value(divisor);
            stack.op(Instruction::I32Const(0));
            stack.op(Instruction::I32Ne);
            stack.op(Instruction::I32And);
        }
    }
}
