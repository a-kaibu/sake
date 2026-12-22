//! ブロックの module の頭: 型・import・関数・export の section。同じ種類のブロックでは同じなので、
//! 翻訳器が一度だけ作って持ち、ブロックごとには本体の code section だけを足す ([`crate::emit::wrap`])。
//!
//! ブロックごとに `wasm_encoder` で頭を作り直すと、一つの module に三万命令ほどかかった
//! (docs/measurements.md「module の頭を一度だけ作る」)。
//!
//! import は演算とメモリの関数 ([`Imports`])、状態の記憶 `env.state` (記憶 0)、速い経路の表とゲストの
//! メモリの領域のある記憶 `env.guest` (記憶 1、[`crate::fast`])、つなぎの関数 `env.chain`
//! ([`crate::chain`]、関数の番号は演算とメモリの関数の後)。export は `run` (`env.chain` の後)。

use wasm_encoder::{EntityType, ExportKind, ExportSection, FunctionSection, ImportSection, Module, TypeSection, ValType};

use crate::abi::Import;

/// ブロックの module が import する演算とメモリの関数。どちらも [`Import::ALL`] の先頭からなので、
/// 関数の番号は [`Import::index`] のまま。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Imports {
    /// 全て (baseline のブロック)。
    All,
    /// メモリの読み書きだけ (最適化の段のブロック: 演算はその場の Wasm の命令で計算する)。import が
    /// 少ないほど、module が小さく、V8 の Instance を作る手間も小さい (docs/measurements.md
    /// 「最適化の段のブロックの import を減らす」)。
    Memory,
    /// [`Imports::Memory`] と、80 ビットの x87 の計算の口 `env.float` ([`crate::float`])。この頭のブロックは x87 のレジスタを
    /// 80 ビットのまま局所変数に持つ。
    Float,
}

/// 最適化の段のブロックが import する関数。
const MEMORY: [Import; 2] = [Import::Load, Import::Store];
const _: () = assert!(
    matches!(Import::ALL, [Import::Load, Import::Store, ..]),
    "最適化の段の import は Import::ALL の先頭 (関数の番号が同じ)"
);

impl Imports {
    /// import する関数 (関数の番号の順)。
    ///
    /// # 契約
    /// - 後: import する関数 (関数の番号の順)。Memory は Import::ALL の先頭の読み書きの二つ @test(a_block_module_is_the_head_and_a_code_section_like_wasm_encoder)
    #[must_use]
    ///
    /// 篩型で絞らない: 決まった並びを返すだけ (長さは型に出ない)
    #[flux_rs::spec(fn(Self) -> &[Import])]
    pub const fn functions(self) -> &'static [Import] {
        match self {
            Imports::All => &Import::ALL,
            Imports::Memory | Imports::Float => &MEMORY,
        }
    }
}

/// ブロックの module の、code section の前までのバイト列。
#[derive(Debug, Clone)]
pub struct Head {
    bytes: Vec<u8>,
    /// `env.chain` の関数の番号 (演算とメモリの関数の後)。
    chain: u32,
    /// `env.flags` の関数の番号 (`env.chain` の後)。
    flags: u32,
    /// `env.float` の関数の番号 (`env.flags` の後。[`Imports::Float`] だけ)。
    float: Option<u32>,
}

impl Head {
    /// `imports` の関数を import する頭を作る。
    ///
    /// # 契約
    /// - 後: 状態の記憶とゲストの記憶、`imports` の関数、`env.chain`、`env.flags` を、Float なら `env.float` も import し、`run(i64) -> i32` を export する module の、code section の前までのバイト列 @test(a_block_module_is_the_head_and_a_code_section_like_wasm_encoder)
    #[must_use]
    pub fn new(imports: Imports) -> Head {
        let mut types = TypeSection::new();
        let mut module_imports = ImportSection::new();
        module_imports.import("env", "state", EntityType::Memory(crate::emit::SHARED_MEMORY));
        module_imports.import("env", "guest", EntityType::Memory(crate::emit::SHARED_MEMORY));
        let mut chain = 0u32;
        for (index, import) in (0u32..).zip(imports.functions().iter().copied()) {
            crate::emit::import_type(&mut types, import);
            module_imports.import("env", import.name(), EntityType::Function(index));
            chain = index.saturating_add(1);
        }
        let flags = chain.saturating_add(1);
        let float = match imports {
            Imports::Float => Some(flags.saturating_add(1)),
            Imports::All | Imports::Memory => None,
        };
        let run = float.unwrap_or(flags).saturating_add(1);
        types.ty().function(crate::chain::PARAMS, crate::chain::RESULTS);
        module_imports.import("env", crate::chain::EXPORT, EntityType::Function(chain));
        types.ty().function(crate::chain::FLAGS_PARAMS, crate::chain::FLAGS_RESULTS);
        module_imports.import("env", crate::chain::FLAGS_EXPORT, EntityType::Function(flags));
        if let Some(float) = float {
            types.ty().function(crate::float::PARAMS, crate::float::RESULTS);
            module_imports.import("env", crate::float::EXPORT, EntityType::Function(float));
        }
        types.ty().function([ValType::I64], [ValType::I32]);
        let mut functions = FunctionSection::new();
        functions.function(run);
        let mut exports = ExportSection::new();
        exports.export("run", ExportKind::Func, run);
        let mut module = Module::new();
        module.section(&types).section(&module_imports).section(&functions).section(&exports);
        Head { bytes: module.finish(), chain, flags, float }
    }

    /// バイト列。
    ///
    /// # 契約
    /// - 後: 頭のバイト列 @test(a_block_module_is_the_head_and_a_code_section_like_wasm_encoder)
    #[must_use]
    ///
    /// 篩型で絞らない: バイト列はどの長さでも (読み出すだけ)
    #[flux_rs::spec(fn(&Self) -> &[u8])]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// `env.chain` の関数の番号。
    ///
    /// # 契約
    /// - 後: `env.chain` の関数の番号 (import した演算とメモリの関数の後) @test(chained_calls_returns_and_jumps_match_at_every_budget)
    #[must_use]
    ///
    /// 篩型で絞らない: 関数の番号は import の並びで決まる定数 (生成の中身を辿るので絞らない)
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub const fn chain(&self) -> u32 {
        self.chain
    }

    /// `env.float` の関数の番号。
    ///
    /// # 契約
    /// - 拒む: `env.float` を import しない頭なら `None`
    /// - 後: `env.float` の関数の番号 (`env.flags` の後) @test(extended_blocks_run_the_same_as_the_reference)
    ///
    /// 篩型で絞らない: 関数の番号は import の並びで決まる定数 (生成の中身を辿るので絞らない)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Option<u32>)]
    pub const fn float(&self) -> Option<u32> {
        self.float
    }

    /// `env.flags` の関数の番号。
    ///
    /// # 契約
    /// - 後: `env.flags` の関数の番号 (`env.chain` の後) @test(the_flags_function_matches_lazy_apply_for_every_op)
    #[must_use]
    ///
    /// 篩型で絞らない: 関数の番号は import の並びで決まる定数 (生成の中身を辿るので絞らない)
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub const fn flags(&self) -> u32 {
        self.flags
    }
}
