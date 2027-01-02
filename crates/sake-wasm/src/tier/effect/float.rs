//! 最適化の段の SSE の浮動小数点の作用: Wasm の f64・f32 の命令で計算する。
//!
//! Wasm の浮動小数点の演算 (足し算・引き算・掛け算・割り算・平方根・整数からの変換) は IEEE 754 の最も近い値への
//! 丸め (偶数への丸め) で、SSE の MXCSR が既定 (全ての例外を隠し、最も近い値へ丸め、FTZ・DAZ なし) のときと
//! 同じ値になる。ただし Wasm は例外のフラグを持たないので、計算が MXCSR の例外のフラグを変えうるときは
//! 命令の前の状態で参照実行器へ抜ける ([`Code::Interpret`]、sake-cpu の `Sse` が MXCSR どおりに計算する)。
//! 自ら計算するのは次が全て成り立つときだけ:
//!
//! - MXCSR の 5 から 15 ビットが [`FAST_MXCSR`]: 隠しが全て立ち、丸めは最も近い値、FTZ・DAZ なし、精度の例外の
//!   フラグ (PE) が立っている (不正確な結果が立てるのは PE だけで、もう立っているので変わらない)。
//! - 演算: 入力が非正規化数でも NaN でもなく (DE・IE が起きない)、結果が正規化数 (OE・UE と、0 で割った ZE・無限大の
//!   入力・IE の無限大・NaN でない) か、0 から作った 0 (足し算・引き算・平方根の 0 は正確、掛け算・割り算は 0 の入力
//!   からだけ。無限大で割った 0 は割られる数が 0 のときだけで、そのときは正確)。
//! - 比較 (CMP・COMIS・UCOMIS): 入力が非正規化数でも NaN でもない (例外が起きず、結果が MXCSR に依らないので MXCSR も見ない)。
//! - 整数への変換: 丸めた (切り捨てた) 値が 32 ビットの符号付きの範囲 (外と NaN は IE)。
//! - 整数からの変換: 倍精度は常に正確でフラグを変えないので MXCSR も見ない。単精度は不正確なら PE。

use sake_cpu::ieee::Size;
use sake_ssa::ir::{Arith, Float, Step, Value};
use wasm_encoder::Instruction;

use super::super::Tier;
use super::guard::{Operands, Relation, Shape, relation};
use super::super::xmm::{ScalarFact, half};
use crate::abi::{self, Code};
use crate::emit::at;

mod convert;
mod operands;

/// 自ら計算する MXCSR の 5 から 15 ビット ([`FAST_MASK`] を掛けた値): 隠しが全て (0x1F80)、丸めは最も近い値、
/// FTZ・DAZ なし、PE (0x20) が立つ。電源投入の値からずれればビルドが止まる (下の const の確かめ)。値を演算で
/// 作らないのは、`|` と `^` が同じ値になり変異試験が見分けられないため。
pub(crate) const FAST_MXCSR: u32 = 0x1FA0;
/// MXCSR の 5 から 15 ビット (PE・DAZ・隠し・丸め・FTZ)。
pub(crate) const FAST_MASK: u32 = 0xFFE0;
const _: () = assert!(FAST_MXCSR & FAST_MASK == FAST_MXCSR, "比べるビットの中");
const _: () = assert!(FAST_MXCSR & !0x20 == sake_cpu::sse::MXCSR_INIT, "電源投入の値に PE を足したもの");

/// 大きさごとの Wasm の命令と定数。
struct Kind {
    from_bits: Instruction<'static>,
    to_bits: Instruction<'static>,
}

/// 大きさ `size` の Wasm の命令と定数。
const fn kind(size: Size) -> Kind {
    match size {
        Size::Single => Kind {
            from_bits: Instruction::F32ReinterpretI32,
            to_bits: Instruction::I32ReinterpretF32,
        },
        Size::Double => Kind {
            from_bits: Instruction::F64ReinterpretI64,
            to_bits: Instruction::I64ReinterpretF64,
        },
    }
}

impl Tier<'_> {
    /// 大きさ `size` の作業用の局所変数 `index` (0 は一つ目のオペランド、1 は二つ目、2 は結果)。
    pub(super) const fn float_local(&self, size: Size, index: u32) -> u32 {
        let base = match size {
            Size::Double => self.floats,
            Size::Single => self.floats.saturating_add(crate::emit::FLOAT_LOCALS),
        };
        base.saturating_add(index)
    }

    /// ブロックの入口で、状態の記憶の MXCSR が既定 ([`FAST_MXCSR`]) かを局所変数 `fast_mxcsr` へ置く。
    pub(in crate::tier) fn load_fast_mxcsr(&mut self) {
        self.konst(0);
        self.op(Instruction::I32Load(at(abi::MXCSR, 2)));
        self.konst(FAST_MASK);
        self.op(Instruction::I32And);
        self.konst(FAST_MXCSR);
        self.op(Instruction::I32Eq);
        self.op(Instruction::LocalSet(self.fast_mxcsr));
    }

    /// MXCSR が既定 ([`FAST_MXCSR`]) でなければ、命令の前の状態で参照実行器へ抜ける。周の中で二つ目からは確かめない
    /// (一つ目を通った後で、MXCSR はブロックの中で変わらない)。
    #[flux_rs::spec(fn(&mut Self, Option<Step>, u32) -> ())]
    pub(super) fn require_fast_mxcsr(&mut self, before: Option<Step>, step: u32) {
        if self.mxcsr_checked {
            return;
        }
        self.mxcsr_checked = true;
        self.op(Instruction::LocalGet(self.fast_mxcsr));
        self.op(Instruction::I32Eqz);
        self.exit_if(before, step, Code::Interpret);
    }

    /// 浮動小数点の作用 `float` (作用 `k`、命令 `step` の中)。例外のフラグを変えうるなら命令の前の状態 `before` で
    /// 参照実行器へ抜ける。
    ///
    /// # 契約
    /// - 前: 作用の使う値は計算してある @caller
    /// - 後: モジュールの説明の条件が全て成り立てば Wasm の f64・f32 で計算して XMM の最下位の欄を書く (整数への変換は値を作用 `k` の値にする)。成り立たなければ XMM も MXCSR も変えずに `before` で Interpret で抜ける @test(optimized_blocks_run_the_same_as_the_reference) @test(sse_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    #[flux_rs::spec(fn(&mut Self, u32, Float, Option<Step>, u32) -> ())]
    pub(super) fn float(&mut self, k: u32, float: Float, before: Option<Step>, step: u32) {
        match float {
            Float::Scalar { op, size, dst, low, high } => {
                // 比較は、番人を通る入力では例外が起きず MXCSR に依らない。
                if !matches!(op, Arith::Compare(_)) {
                    self.require_fast_mxcsr(before, step);
                }
                let first = (op != Arith::Sqrt).then_some(dst);
                let operands = self.scalar_operands(k, size, first, [low, high]);
                let Operands { a, b, r, .. } = operands;
                match operation(op, size) {
                    Operation::Unary(instruction) => {
                        self.op(Instruction::LocalGet(b));
                        self.op(instruction);
                    }
                    Operation::Binary(instruction) => {
                        self.op(Instruction::LocalGet(a));
                        self.op(Instruction::LocalGet(b));
                        self.op(instruction);
                    }
                    // MIN・MAX: 比べて真なら一つ目、偽 (NaN・0 どうしを含む) なら二つ目。
                    Operation::Pick(compare) => {
                        self.op(Instruction::LocalGet(a));
                        self.op(Instruction::LocalGet(b));
                        self.op(Instruction::LocalGet(a));
                        self.op(Instruction::LocalGet(b));
                        self.op(compare);
                        self.op(Instruction::Select);
                    }
                    // 比較のマスクは作業用の局所変数を通さず、番人の後で XMM へ置く。
                    Operation::Mask(relation) => {
                        self.guard(Shape::Scalar(size), op, operands, before, step);
                        if !operands.b_known
                            && !operands.same
                            && let Some(source) = self.direct(k)
                            && self.xmm_known.get(source).copied().flatten().is_none()
                        {
                            self.set_xmm_fact(source, Some(ScalarFact { size, from_i32: false }));
                        }
                        return self.mask_low(size, relation, operands, dst);
                    }
                }
                self.op(Instruction::LocalSet(r));
                // 同じ精度で i32 由来の二つなら、絶対値は 0 か [1, 2^31]。一方が 0 なら積は正確な符号付きの 0、
                // それ以外は [1, 2^62] にあり、両精度で丸めても正規化数。MXCSR の入口検査は必要。
                let i32_product = op == Arith::Mul && operands.a_known && operands.b_known
                    && self.xmm_from_i32(half(dst, 0)) && self.direct(k).is_some_and(|source| self.xmm_from_i32(source));
                if !i32_product {
                    self.guard(Shape::Scalar(size), op, operands, before, step);
                    // 確かめを抜けた実行では、確かめた二つ目の入力の半分の値は正規化数か 0 (パックと同じ)。
                    // 確かめは周の中で読むたびに最初の一度だけ出るので、周を繰り返しても使う前に必ず確かめている。
                    // 値の由来が分かっていないときだけ記す (i32 から作ったと分かっている値の記しを消さない)。
                    if !operands.b_known
                        && (matches!(op, Arith::Sqrt) || !operands.same)
                        && let Some(source) = self.direct(k)
                        && self.xmm_known.get(source).copied().flatten().is_none()
                    {
                        self.set_xmm_fact(source, Some(ScalarFact { size, from_i32: false }));
                    }
                }
                self.op(Instruction::LocalGet(r));
                self.op(kind(size).to_bits);
                self.set_low(size, Some(ScalarFact { size, from_i32: false }), half(dst, 0));
            }
            Float::FromInt { size, dst, value } => self.convert_int(size, dst, value, before, step),
            Float::FromInts { dst, values } => self.convert_ints(dst, values),
            Float::CompareFlags { size, signaling: _, a, low, high } => self.compare_flags(k, size, a, [low, high], before, step),
            Float::Resize { from, dst, low, high } => self.resize(k, from, dst, [low, high], before, step),
            Float::Vector { op, dst, src } => self.vector(k, op, dst, src, before, step),
            Float::Shift { op, lane, dst, count } => self.shift_by(k, (op, lane), dst, count),
            Float::Packed { op, size, dst, src } => self.packed(k, (op, size, dst, src), before, step),
            Float::ToInt { size, fraction, low, high } => self.float_as_int(k, (size, fraction), [low, high], before, step),
            // 欄ごとの変換と同じ (片方でも範囲の外なら、書く前のこの命令の中で抜ける)。
            Float::ToIntPair { fraction, values: [low, high], upper } => {
                let value = if upper { high } else { low };
                self.float_as_int(k, (Size::Single, fraction), [value, value], before, step);
            }
        }
    }

    /// スカラーの計算と比較の二つのオペランド (一つ目は XMM `first` の最下位の欄。無ければ読まない) を作業用の局所変数へ置く。
    /// 二つ目を直に読む半分が一つ目と同じなら、一つ目の局所変数を使う。
    #[flux_rs::spec(fn(&mut Self, u32, Size, Option<sake_cpu::RegBits>, [Value; 2]) -> Operands)]
    fn scalar_operands(&mut self, k: u32, size: Size, first: Option<sake_cpu::RegBits>, [low, high]: [Value; 2]) -> Operands {
        let known = |tier: &Self, at: usize| tier.xmm_known.get(at).copied().flatten() == Some(size);
        let first = first.map(|xmm| half(xmm, 0));
        let direct = self.direct(k);
        let same = direct.is_some() && direct == first;
        let a = self.float_local(size, 0);
        let b = if same { a } else { self.float_local(size, 1) };
        if let Some(first) = first {
            self.half_bits(size, first);
            self.op(kind(size).from_bits);
            self.op(Instruction::LocalSet(a));
        }
        if !same {
            match direct {
                Some(source) => self.half_bits(size, source),
                None => self.operand_bits(size, low, high),
            }
            self.op(kind(size).from_bits);
            self.op(Instruction::LocalSet(b));
        }
        let a_known = first.is_some_and(|first| known(self, first));
        let b_known = direct.is_some_and(|source| known(self, source));
        Operands { a, b, r: self.float_local(size, 2), a_known, b_known, same }
    }

    /// 作用 `k` の計算の二つ目のオペランドを直に読む半分 ([`crate::tier::xmm::Plan::direct`])。
    pub(super) fn direct(&self, k: u32) -> Option<usize> {
        usize::try_from(k).ok().and_then(|k| self.xmm.direct.get(k).copied()).flatten()
    }
}

/// スカラーの演算の Wasm の形。
enum Operation {
    /// 二つ目のオペランドだけの命令 (平方根)。
    Unary(Instruction<'static>),
    /// 二つのオペランドの命令。
    Binary(Instruction<'static>),
    /// 比べる命令: 真なら一つ目、偽なら二つ目を選ぶ (MIN・MAX)。
    Pick(Instruction<'static>),
    /// 欄のマスクを作る比較 (CMP)。
    Mask(Relation),
}

/// 演算 `op` の Wasm の形。
const fn operation(op: Arith, size: Size) -> Operation {
    match (op, size) {
        (Arith::Add, Size::Single) => Operation::Binary(Instruction::F32Add),
        (Arith::Sub, Size::Single) => Operation::Binary(Instruction::F32Sub),
        (Arith::Mul, Size::Single) => Operation::Binary(Instruction::F32Mul),
        (Arith::Div, Size::Single) => Operation::Binary(Instruction::F32Div),
        (Arith::Sqrt, Size::Single) => Operation::Unary(Instruction::F32Sqrt),
        (Arith::Min, Size::Single) => Operation::Pick(Instruction::F32Lt),
        (Arith::Max, Size::Single) => Operation::Pick(Instruction::F32Gt),
        (Arith::Add, Size::Double) => Operation::Binary(Instruction::F64Add),
        (Arith::Sub, Size::Double) => Operation::Binary(Instruction::F64Sub),
        (Arith::Mul, Size::Double) => Operation::Binary(Instruction::F64Mul),
        (Arith::Div, Size::Double) => Operation::Binary(Instruction::F64Div),
        (Arith::Sqrt, Size::Double) => Operation::Unary(Instruction::F64Sqrt),
        (Arith::Min, Size::Double) => Operation::Pick(Instruction::F64Lt),
        (Arith::Max, Size::Double) => Operation::Pick(Instruction::F64Gt),
        (Arith::Compare(predicate), _) => Operation::Mask(relation(predicate, Shape::Scalar(size))),
    }
}
