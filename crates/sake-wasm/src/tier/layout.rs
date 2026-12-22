//! 最適化の段の関数の局所変数の並び。

use sake_ssa::ir::Block;

use super::{ENTRY, FIRST_VALUE, mmx, x87, xmm};

/// 最適化の段の関数の局所変数の並び (値の i32 の後の、浮動小数点と XMM と x87 の局所変数)。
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
    /// x87 の i64 の局所変数の数。
    pub(super) x87_wides: u32,
    /// x87 の f64 の局所変数の数。
    pub(super) x87_reals: u32,
    /// MM レジスタの局所変数。
    pub(super) mmx: mmx::Plan,
    /// v128 の局所変数の数 (XMM の写しと MM レジスタ)。
    pub(super) vectors: u32,
}

impl Layout {
    /// 値が `values` 個のブロック `block` の局所変数の並び (SSE の浮動小数点の作用があれば SSE の局所変数、`x87` の見通しが
    /// x87 を使えば x87 の局所変数、MMX の命令があれば MMX の局所変数を足す)。
    ///
    /// # 契約
    /// - 後: i32 の局所変数 (値・入口・速い MXCSR・x87 の i32・MMX の i32) の後に、浮動小数点・XMM の半分と写し・MM レジスタ・x87 の i64・x87 の f64 の局所変数が重ならずに並ぶ @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier) @test(sse_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    ///
    /// 篩型で絞らない: 番号はどの値でも (飽和の足し算で並べるだけ)
    #[flux_rs::spec(fn(&Block, u32, &x87::Plan) -> Layout)]
    pub(super) fn new(block: &Block, values: u32, x87: &x87::Plan) -> Layout {
        let has_floats = block.effects.iter().any(|effect| matches!(effect, sake_ssa::ir::Effect::Float(_)));
        let base_i32 = values.saturating_add(6).saturating_add(FIRST_VALUE.saturating_sub(ENTRY)).saturating_add(u32::from(has_floats));
        let x87_i32 = if x87.any { x87::I32_LOCALS.saturating_add(x87.rcs) } else { 0 };
        let has_mmx = mmx::used(block);
        let i32_locals = base_i32.saturating_add(x87_i32).saturating_add(u32::from(has_mmx));
        let floats = ENTRY.saturating_add(i32_locals);
        let fast_mxcsr = ENTRY.saturating_add(base_i32).saturating_sub(1);
        let float_count = if has_floats { crate::emit::FLOAT_LOCALS.saturating_mul(2) } else { 0 };
        let plan = xmm::plan(block, floats.saturating_add(float_count));
        // MM レジスタの v128 は XMM の写しの後に続ける (宣言は一組)。
        let mmx_first = floats.saturating_add(float_count).saturating_add(plan.count).saturating_add(plan.vector_count);
        let mmx = mmx::plan(block, floats.saturating_sub(1), mmx_first);
        let vectors = plan.vector_count.saturating_add(mmx.count);
        let x87_wide = mmx_first.saturating_add(mmx.count);
        // home を持つのは、入口で読む欄と、周を繰り返すなら周の中で書く欄 (周の終わりに home へ写す) だけ。
        let homes = x87.needs.loaded | if x87.loopable { x87.needs.written } else { 0 };
        let x87_reals = if x87.any { x87::Locals::reals(x87.values, homes) } else { 0 };
        let x87_wides = if x87.any { x87::I64_LOCALS } else { 0 };
        let locals = x87::Locals::new(ENTRY.saturating_add(base_i32), x87_wide, x87_wide.saturating_add(x87_wides), homes);
        Layout { has_floats, i32_locals, floats, fast_mxcsr, xmm: plan, x87: locals, x87_wides, x87_reals, mmx, vectors }
    }
}

