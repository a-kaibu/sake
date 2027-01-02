//! 64 ビットのブロックの module の頭: 型・import・関数・export の section (32 ビットの [`crate::head`] と同じく、一度だけ作る)。

use wasm_encoder::{EntityType, ExportKind, ExportSection, FunctionSection, ImportSection, Module, TypeSection, ValType};

/// ブロックの module の、code section の前までのバイト列。
#[derive(Debug, Clone)]
pub struct Head {
    bytes: Vec<u8>,
    /// module の関数 `chain` の code section の一つ分。
    follow: Vec<u8>,
}

impl Head {
    /// 頭を作る。
    ///
    /// # 契約
    /// - 後: 状態の記憶・ゲストの記憶と、関数 `env.load`・`env.store`・`env.compute` (この順) と表 `env.links` を import し、関数 `chain` と `run(i64) -> i32` を持ち `run` を export する module の、code section の前までのバイト列 @test(x64_modules_run_the_same_as_the_reference)
    #[must_use]
    pub fn new() -> Head {
        let mut types = TypeSection::new();
        let mut imports = ImportSection::new();
        crate::emit::import_memories(&mut imports);
        types.ty().function([ValType::I64, ValType::I32], [ValType::I32]);
        types.ty().function([ValType::I32, ValType::I64, ValType::I64, ValType::I64], [ValType::I64]);
        types.ty().function([ValType::I64], [ValType::I32]);
        types.ty().function(crate::chain::WIDE_PARAMS, crate::chain::RESULTS);
        for (name, kind) in [("load", 0), ("store", 0), ("compute", 1)] {
            imports.import("env", name, EntityType::Function(kind));
        }
        imports.import("env", "links", EntityType::Table(crate::chain::table_type()));
        let mut functions = FunctionSection::new();
        functions.function(3).function(2);
        let mut exports = ExportSection::new();
        exports.export("run", ExportKind::Func, super::writer::RUN);
        let mut module = Module::new();
        module.section(&types).section(&imports).section(&functions).section(&exports);
        Head { bytes: module.finish(), follow: crate::chain::chain_entry(crate::chain::Key::Wide, 2) }
    }

    /// バイト列。
    ///
    /// # 契約
    /// - 後: 頭のバイト列 @test(x64_modules_run_the_same_as_the_reference)
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

impl Head {
    /// code section の、`run` の前に置く関数 `chain` の一つ分。
    ///
    /// # 契約
    /// - 後: 関数 `chain` の大きさと本体 @test(x64_modules_run_the_same_as_the_reference)
    #[must_use]
    pub fn follow(&self) -> &[u8] {
        &self.follow
    }
}

impl Default for Head {
    fn default() -> Head {
        Head::new()
    }
}
