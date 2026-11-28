//! ブロックの module の頭: 型・import・関数・export の section。どのブロックでも同じなので、翻訳器が
//! 一度だけ作って持ち、ブロックごとには本体の code section だけを足す ([`crate::emit::wrap`])。
//!
//! ブロックごとに `wasm_encoder` で頭を作り直すと、一つの module に三万命令ほどかかった
//! (docs/measurements.md「module の頭を一度だけ作る」)。
//!
//! import は全ての関数 ([`Import::ALL`])、状態の記憶 `env.state` (記憶 0)、速い経路の表とゲストの
//! メモリの領域のある記憶 `env.guest` (記憶 1、[`crate::fast`])、つなぎの関数 `env.chain`
//! ([`crate::chain`])。export は `run`。

use wasm_encoder::{EntityType, ExportKind, ExportSection, FunctionSection, ImportSection, Module, TypeSection, ValType};

use crate::abi::Import;
use crate::emit::{CHAIN_FUNCTION, RUN_TYPE};

/// ブロックの module の、code section の前までのバイト列。
#[derive(Debug, Clone)]
pub struct Head {
    bytes: Vec<u8>,
}

impl Head {
    /// 頭を作る。
    #[must_use]
    pub fn new() -> Head {
        let mut types = TypeSection::new();
        let mut imports = ImportSection::new();
        imports.import("env", "state", EntityType::Memory(crate::emit::SHARED_MEMORY));
        imports.import("env", "guest", EntityType::Memory(crate::emit::SHARED_MEMORY));
        for (index, import) in (0u32..).zip(Import::ALL) {
            crate::emit::import_type(&mut types, import);
            imports.import("env", import.name(), EntityType::Function(index));
        }
        types.ty().function(crate::chain::PARAMS, crate::chain::RESULTS);
        imports.import("env", crate::chain::EXPORT, EntityType::Function(CHAIN_FUNCTION));
        types.ty().function([ValType::I64], [ValType::I32]);
        let mut functions = FunctionSection::new();
        functions.function(RUN_TYPE);
        let mut exports = ExportSection::new();
        exports.export("run", ExportKind::Func, RUN_TYPE);
        let mut module = Module::new();
        module.section(&types).section(&imports).section(&functions).section(&exports);
        Head { bytes: module.finish() }
    }

    /// バイト列。
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

impl Default for Head {
    fn default() -> Head {
        Head::new()
    }
}
