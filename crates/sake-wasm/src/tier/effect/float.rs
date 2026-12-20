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
//! - 整数への変換: 丸めた (切り捨てた) 値が 32 ビットの符号付きの範囲 (外と NaN は IE)。
//! - 整数からの変換: 倍精度は常に正確でフラグを変えないので MXCSR も見ない。単精度は不正確なら PE。

use sake_cpu::ieee::Size;
use sake_ssa::ir::{Arith, Float, Step};
use wasm_encoder::Instruction;

use super::super::Tier;
use super::guard::{Operands, Shape};
use super::super::xmm::{HIGH_LANE, ScalarFact, half};
use crate::abi::{self, Code};
use crate::emit::at;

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
    abs: Instruction<'static>,
    ge: Instruction<'static>,
    lt: Instruction<'static>,
    eq: Instruction<'static>,
    /// 最小の正規化数。
    min_normal: Instruction<'static>,
    /// 無限大。
    infinity: Instruction<'static>,
    /// 0。
    zero: Instruction<'static>,
}

/// 大きさ `size` の Wasm の命令と定数。
///
/// # 契約
/// - 後: 単精度は f32、倍精度は f64 の命令と定数
fn kind(size: Size) -> Kind {
    match size {
        Size::Single => Kind {
            from_bits: Instruction::F32ReinterpretI32,
            to_bits: Instruction::I32ReinterpretF32,
            abs: Instruction::F32Abs,
            ge: Instruction::F32Ge,
            lt: Instruction::F32Lt,
            eq: Instruction::F32Eq,
            min_normal: Instruction::F32Const(f32::MIN_POSITIVE.into()),
            infinity: Instruction::F32Const(f32::INFINITY.into()),
            zero: Instruction::F32Const(0.0f32.into()),
        },
        Size::Double => Kind {
            from_bits: Instruction::F64ReinterpretI64,
            to_bits: Instruction::I64ReinterpretF64,
            abs: Instruction::F64Abs,
            ge: Instruction::F64Ge,
            lt: Instruction::F64Lt,
            eq: Instruction::F64Eq,
            min_normal: Instruction::F64Const(f64::MIN_POSITIVE.into()),
            infinity: Instruction::F64Const(f64::INFINITY.into()),
            zero: Instruction::F64Const(0.0f64.into()),
        },
    }
}

impl Tier<'_> {
    /// 大きさ `size` の作業用の局所変数 `index` (0 は一つ目のオペランド、1 は二つ目、2 は結果)。
    ///
    /// # 契約
    /// - 前: `index` は FLOAT_LOCALS より小さい @caller
    /// - 後: 倍精度は f64 の、単精度は f32 の作業用の局所変数の番号
    ///
    /// 篩型で絞らない: 番号はどの値でも (局所変数の割り当てを辿るので絞らない)
    #[flux_rs::spec(fn(&Self, Size, u32) -> u32)]
    const fn float_local(&self, size: Size, index: u32) -> u32 {
        let base = match size {
            Size::Double => self.floats,
            Size::Single => self.floats.saturating_add(crate::emit::FLOAT_LOCALS),
        };
        base.saturating_add(index)
    }

    /// ブロックの入口で、状態の記憶の MXCSR が既定 ([`FAST_MXCSR`]) かを局所変数 `fast_mxcsr` へ置く。
    ///
    /// # 契約
    /// - 前: 浮動小数点の作用があるブロック (fast_mxcsr を宣言する) @caller
    /// - 後: MXCSR & FAST_MASK == FAST_MXCSR なら 1、でなければ 0 を fast_mxcsr へ置く命令を足す
    /// - 変える: self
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
    ///
    /// # 契約
    /// - 後: 周の中で最初なら、入口で読んだ fast_mxcsr が 0 なら `before` で Interpret で抜ける命令を足す。二つ目からは何も足さない
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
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

    /// 局所変数 `local` の値が 0 か、最小の正規化数以上の大きさ (無限大を含む) かを積む: 非正規化数 (DE) と NaN
    /// なら 0。無限大の入力は結果が無限大か NaN か 0 になり、0 は 0 の入力 (割られる数) からのときだけ正確なので、
    /// 結果の条件が見分ける。
    ///
    /// # 契約
    /// - 後: |x| が最小の正規化数以上か、x が 0 なら 1 を積む命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Size, u32) -> ())]
    pub(super) fn not_denormal(&mut self, size: Size, local: u32) {
        let k = kind(size);
        self.op(Instruction::LocalGet(local));
        self.op(k.abs);
        self.op(k.min_normal);
        self.op(k.ge);
        self.zero(size, local);
        self.op(Instruction::I32Or);
    }

    /// 局所変数 `local` の値が正規化数かを積む。
    ///
    /// # 契約
    /// - 後: |x| が最小の正規化数以上で無限大より小さければ 1 を積む命令を足す (NaN は 0)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Size, u32) -> ())]
    pub(super) fn normal(&mut self, size: Size, local: u32) {
        let k = kind(size);
        self.op(Instruction::LocalGet(local));
        self.op(k.abs.clone());
        self.op(k.min_normal);
        self.op(k.ge);
        self.op(Instruction::LocalGet(local));
        self.op(k.abs);
        self.op(k.infinity);
        self.op(k.lt);
        self.op(Instruction::I32And);
    }

    /// 局所変数 `local` の値が 0 (+0 か -0) かを積む。
    ///
    /// # 契約
    /// - 後: x == 0 なら 1 を積む命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Size, u32) -> ())]
    pub(super) fn zero(&mut self, size: Size, local: u32) {
        let k = kind(size);
        self.op(Instruction::LocalGet(local));
        self.op(k.zero);
        self.op(k.eq);
    }

    /// 浮動小数点の作用 `float` (作用 `k`、命令 `step` の中)。例外のフラグを変えうるなら命令の前の状態 `before` で
    /// 参照実行器へ抜ける。
    ///
    /// # 契約
    /// - 前: 作用の使う値は計算してある @caller
    /// - 後: モジュールの説明の条件が全て成り立てば Wasm の f64・f32 で計算して XMM の最下位の欄を書く (整数への変換は値を作用 `k` の値にする)。成り立たなければ XMM も MXCSR も変えずに `before` で Interpret で抜ける @test(optimized_blocks_run_the_same_as_the_reference) @test(sse_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Float, Option<Step>, u32) -> ())]
    pub(super) fn float(&mut self, k: u32, float: Float, before: Option<Step>, step: u32) {
        match float {
            Float::Scalar { op, size, dst, low, high } => {
                self.require_fast_mxcsr(before, step);
                let kd = kind(size);
                let dst_half = half(dst, 0);
                let direct = self.direct(k);
                // 二つ目が一つ目と同じ半分 (平方根を除く) なら一つ目の局所変数を使う。
                let same = direct == Some(dst_half) && op != Arith::Sqrt;
                let (a, r) = (self.float_local(size, 0), self.float_local(size, 2));
                let b = if same { a } else { self.float_local(size, 1) };
                if op != Arith::Sqrt {
                    self.half_bits(size, dst_half);
                    self.op(kd.from_bits.clone());
                    self.op(Instruction::LocalSet(a));
                }
                if !same {
                    match direct {
                        Some(source) => self.half_bits(size, source),
                        None => self.operand_bits(size, low, high),
                    }
                    self.op(kd.from_bits.clone());
                    self.op(Instruction::LocalSet(b));
                }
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
                }
                self.op(Instruction::LocalSet(r));
                // この周に同じ精度で作った値なら入力の番人は不要。二つ目の値は、
                // 直に読んだ半分だけを調べる (メモリや以前に読んだ値には仮定を置かない)。
                let known = |tier: &Self, at: usize| tier.xmm_known.get(at).copied().flatten() == Some(size);
                let a_known = known(self, dst_half);
                let b_known = direct.is_some_and(|source| known(self, source));
                // 同じ精度で i32 由来の二つなら、絶対値は 0 か [1, 2^31]。一方が 0 なら積は正確な符号付きの 0、
                // それ以外は [1, 2^62] にあり、両精度で丸めても正規化数。MXCSR の入口検査は必要。
                let i32_product = op == Arith::Mul && a_known && b_known
                    && self.xmm_from_i32(dst_half) && direct.is_some_and(|source| self.xmm_from_i32(source));
                if !i32_product {
                    self.guard(Shape::Scalar(size), op, Operands { a, b, r, a_known, b_known, same }, before, step);
                }
                self.op(Instruction::LocalGet(r));
                self.op(kd.to_bits);
                self.set_low(ScalarFact { size, from_i32: false }, dst_half);
            }
            Float::FromInt { size, dst, value } => self.convert_int(size, dst, value, before, step),
            Float::Packed { op, size, dst, src } => self.packed(k, (op, size, dst, src), before, step),
            Float::ToInt { size, truncate, low, high } => {
                self.require_fast_mxcsr(before, step);
                let r = self.float_local(Size::Double, 2);
                match self.direct(k) {
                    Some(source) => self.half_bits(size, source),
                    None => self.operand_bits(size, low, high),
                }
                self.op(kind(size).from_bits);
                if size == Size::Single {
                    self.op(Instruction::F64PromoteF32);
                }
                self.op(if truncate { Instruction::F64Trunc } else { Instruction::F64Nearest });
                self.op(Instruction::LocalSet(r));
                // 範囲の外と NaN (比べると偽) は IE。
                self.op(Instruction::LocalGet(r));
                self.op(Instruction::F64Const((-2_147_483_648.0f64).into()));
                self.op(Instruction::F64Ge);
                self.op(Instruction::LocalGet(r));
                self.op(Instruction::F64Const(2_147_483_647.0f64.into()));
                self.op(Instruction::F64Le);
                self.op(Instruction::I32And);
                self.op(Instruction::I32Eqz);
                self.exit_if(before, step, Code::Interpret);
                self.op(Instruction::LocalGet(r));
                self.op(Instruction::I32TruncF64S);
                self.yielded(k);
            }
        }
    }

    /// CVTSI2SS・CVTSI2SD: 整数 `value` を変換して XMM `dst` の最下位の欄にする。単精度は不正確なら PE なので MXCSR が
    /// 既定でなければ命令の前の状態 `before` で抜ける。整数から作った値は 0 か正規化数。
    ///
    /// # 契約
    /// - 前: 値 `value` は計算してある @caller
    /// - 後: 変換した値を XMM の下位の半分の局所変数へ置く命令を足し (単精度は上位の欄を残す)、正規化数か 0 と記す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Size, u8, sake_ssa::ir::Value, Option<Step>, u32) -> ())]
    fn convert_int(&mut self, size: Size, dst: u8, value: sake_ssa::ir::Value, before: Option<Step>, step: u32) {
        match size {
            // 不正確なら PE。
            Size::Single => self.require_fast_mxcsr(before, step),
            // 32 ビットの整数は倍精度で常に正確 (フラグを変えない)。
            Size::Double => {}
        }
        self.value(value);
        self.op(match size {
            Size::Single => Instruction::F32ConvertI32S,
            Size::Double => Instruction::F64ConvertI32S,
        });
        self.op(kind(size).to_bits);
        self.set_low(ScalarFact { size, from_i32: true }, half(dst, 0));
    }

    /// 作用 `k` の計算の二つ目のオペランドを直に読む半分 ([`crate::tier::xmm::Plan::direct`])。
    ///
    /// # 契約
    /// - 拒む: 直に読まなければ None
    /// - 後: 直に読む半分
    ///
    /// 篩型で絞らない: 番号はどの値でも (局所変数の割り当てを辿るので絞らない)
    #[flux_rs::spec(fn(&Self, u32) -> Option<usize>)]
    fn direct(&self, k: u32) -> Option<usize> {
        usize::try_from(k).ok().and_then(|k| self.xmm.direct.get(k).copied()).flatten()
    }

    /// 半分 `source` の下位の値のビットを積む: 単精度は下位の欄の i32、倍精度は半分の i64。
    ///
    /// # 契約
    /// - 後: 単精度は半分の下位 32 ビット、倍精度は半分の 64 ビットを積む命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Size, usize) -> ())]
    fn half_bits(&mut self, size: Size, source: usize) {
        self.op(Instruction::LocalGet(self.half_local(source)));
        if size == Size::Single {
            self.op(Instruction::I32WrapI64);
        }
    }

    /// スタックの上の値のビット (単精度は i32、倍精度は i64) を半分 `dst` の下位の値にする (単精度は上位の欄を残す)。
    ///
    /// # 契約
    /// - 前: スタックの上のビットは `fact` の精度と範囲を満たす @caller
    /// - 後: 半分の局所変数の下位の値を置き換える命令を足し、半分を書いて `fact` の範囲と記す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, ScalarFact, usize) -> ())]
    fn set_low(&mut self, fact: ScalarFact, dst: usize) {
        let size = fact.size;
        let local = self.half_local(dst);
        if size == Size::Single {
            self.op(Instruction::I64ExtendI32U);
            self.op(Instruction::LocalGet(local));
            self.op(Instruction::I64Const(HIGH_LANE.cast_signed()));
            self.op(Instruction::I64And);
            self.op(Instruction::I64Or);
        }
        self.op(Instruction::LocalSet(local));
        self.wrote_half(dst, Some(fact));
    }

    /// オペランドのビット (`low`・`high` の値) を積む: 単精度は `low` の i32、倍精度は (`high` << 32) | `low` の i64。
    ///
    /// # 契約
    /// - 前: 値 `low`・`high` は計算してある @caller
    /// - 後: 単精度は low、倍精度は high:low の 64 ビットを積む命令を足す
    /// - 変える: self
    fn operand_bits(&mut self, size: Size, low: sake_ssa::ir::Value, high: sake_ssa::ir::Value) {
        match size {
            Size::Single => self.value(low),
            Size::Double => {
                self.value(high);
                self.op(Instruction::I64ExtendI32U);
                self.op(Instruction::I64Const(32));
                self.op(Instruction::I64Shl);
                self.value(low);
                self.op(Instruction::I64ExtendI32U);
                self.op(Instruction::I64Or);
            }
        }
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
}

/// 演算 `op` の Wasm の形。
///
/// # 契約
/// - 後: 大きさ `size` の add・sub・mul・div・sqrt と、MIN は lt、MAX は gt で選ぶ形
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
    }
}
