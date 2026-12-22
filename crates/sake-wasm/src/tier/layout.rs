//! 最適化の段の関数の局所変数の並び。

use sake_ssa::ir::Block;

use super::{ENTRY, FIRST_VALUE, mmx, x87, xmm};

/// 最適化の段の関数の局所変数の並び (値の i32 の後の、浮動小数点と XMM と x87 か MMX の局所変数)。
pub(super) struct Layout {
    /// SSE の浮動小数点の作用があるか。
    pub(super) has_floats: bool,
    /// i32 の局所変数の数 (ENTRY から)。
    pub(super) i32_locals: u32,
    /// 浮動小数点の局所変数の初め。
    pub(super) floats: u32,
    /// 速い MXCSR の判定の局所変数。
    pub(super) fast_mxcsr: u32,
    /// XMM の半分と写しの局所変数。
    pub(super) xmm: xmm::Plan,
    /// x87 の局所変数。
    pub(super) x87: x87::Locals,
    /// 局所変数を置いた MMX の見通し。
    pub(super) mmx: mmx::Plan,
    /// XMM と MM レジスタの v128 の局所変数の数。
    pub(super) vectors: u32,
    /// x87 か MMX の i64 の局所変数の数。
    pub(super) x87_wides: u32,
    /// x87 の f64 の局所変数の数。
    pub(super) x87_reals: u32,
}

impl Layout {
    /// 値が `values` 個のブロック `block` の局所変数の並び (SSE の浮動小数点の作用があれば SSE の局所変数、`x87` の見通しが
    /// x87 を使えば x87 の、`mmx` の見通しが MMX を使えば MMX の局所変数を足す。一つのブロックが使うのは片方だけ)。
    ///
    /// # 契約
    /// - 後: i32 の局所変数 (値・入口・速い MXCSR・x87 か MMX の i32) の後に、浮動小数点・XMM の半分と写し・MM レジスタ・x87 か MMX の i64・x87 の f64 の局所変数が重ならずに並ぶ @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier) @test(sse_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    ///
    /// 篩型で絞らない: 番号はどの値でも (飽和の足し算で並べるだけ)
    #[flux_rs::spec(fn(&Block, u32, &x87::Plan, mmx::Plan) -> Layout)]
    pub(super) fn new(block: &Block, values: u32, x87: &x87::Plan, mmx: mmx::Plan) -> Layout {
        let has_floats = block.effects.iter().any(|effect| matches!(effect, sake_ssa::ir::Effect::Float(_)));
        let base_i32 = values.saturating_add(6).saturating_add(FIRST_VALUE.saturating_sub(ENTRY)).saturating_add(u32::from(has_floats));
        // home を持つのは、入口で読む欄と、周を繰り返すなら周の中で書く欄 (周の終わりに home へ写す) だけ。
        let homes = x87.needs.loaded | if x87.loopable { x87.needs.written } else { 0 };
        let x87_values = x87::Locals::reals(x87.values, homes);
        let x87_i32 = if x87.any { x87::I32_LOCALS.saturating_add(x87.rcs).saturating_add(if x87.form.extended() { x87_values } else { 0 }) } else { u32::from(mmx.any) };
        let i32_locals = base_i32.saturating_add(x87_i32);
        let floats = ENTRY.saturating_add(i32_locals);
        let fast_mxcsr = ENTRY.saturating_add(base_i32).saturating_sub(1);
        let float_count = if has_floats { crate::emit::FLOAT_LOCALS.saturating_mul(2) } else { 0 };
        let plan = xmm::plan(block, floats.saturating_add(float_count));
        let registers = floats.saturating_add(float_count).saturating_add(plan.count).saturating_add(plan.vector_count);
        let vectors = plan.vector_count.saturating_add(mmx.vectors());
        let x87_wide = registers.saturating_add(mmx.vectors());
        // 値は、倍精度の形なら f64、80 ビットの形なら i64 と i32 の組。どちらも作業用の i64 の後に並ぶ。
        let (x87_reals, x87_wides) = match (x87.any, x87.form) {
            (false, _) => (0, u32::from(mmx.any)),
            (true, x87::Form::Native(_)) => (x87_values, x87::I64_LOCALS),
            (true, x87::Form::Extended(_)) => (0, x87::I64_LOCALS.saturating_add(x87_values)),
        };
        let locals = x87::Locals::new(ENTRY.saturating_add(base_i32), x87_wide, x87_wide.saturating_add(x87::I64_LOCALS), homes);
        let mmx = mmx.place(registers, x87_wide, ENTRY.saturating_add(base_i32));
        Layout { has_floats, i32_locals, floats, fast_mxcsr, xmm: plan, x87: locals, mmx, vectors, x87_wides, x87_reals }
    }
}

