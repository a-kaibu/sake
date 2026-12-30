//! wasm の命令の種類。

use super::*;

/// Wasm の命令の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// 状態の記憶のレジスタ・EIP・EFLAGS の欄の読み書き。
    State,
    /// 状態の記憶のそれ以外の欄 (実行中のブロック・命令の数・速い経路の表と領域の基底・受け渡しの領域)。
    Abi,
    /// ゲストの記憶 (速い経路の表と、ゲストのメモリの領域) の読み書き。
    Guest,
    /// import (メモリの読み書きと演算の helper) の呼び出し。
    Helper,
    /// 遅延したフラグを作る `env.flags` の呼び出し。
    Flags,
    /// つなぎ (`env.chain` の末尾呼び出し)。
    Chain,
    /// 局所変数の読み書き。
    Local,
    /// 定数。
    Const,
    /// 制御 (block・loop・if・end・分岐・return)。
    Control,
    /// 演算 (比較・選択・捨てるを含む)。
    Alu,
    /// 浮動小数点の演算・比較・定数・整数との変換と読み替え (SSE の計算)。
    Float,
    /// v128 の SIMD の命令 (SSE のパックの計算と、その条件・XMM の写しの組み立てと、MMX の計算)。
    Simd,
    /// それ以外 (最適化の段が作らないはずの命令。試験が 0 であることを確かめる)。
    Other,
}

impl Kind {
    /// 全ての種類 (表の順)。
    pub const ALL: [Kind; 13] = [Kind::State, Kind::Abi, Kind::Guest, Kind::Helper, Kind::Flags, Kind::Chain, Kind::Local, Kind::Const, Kind::Control, Kind::Alu, Kind::Float, Kind::Simd, Kind::Other];

    /// 表の位置と名前 (種類ごとに一か所で決める)。
    const fn row(self) -> (usize, &'static str) {
        match self {
            Kind::State => (0, "state"),
            Kind::Abi => (1, "abi"),
            Kind::Guest => (2, "guest"),
            Kind::Helper => (3, "helper"),
            Kind::Flags => (4, "flags"),
            Kind::Chain => (5, "chain"),
            Kind::Local => (6, "local"),
            Kind::Const => (7, "const"),
            Kind::Control => (8, "control"),
            Kind::Alu => (9, "alu"),
            Kind::Float => (10, "float"),
            Kind::Simd => (11, "simd"),
            Kind::Other => (12, "other"),
        }
    }

    /// 表の名前。
    ///
    /// # 契約
    /// - 後: 種類の表の名前 (全て違う) @test(every_kind_has_a_distinct_name)
    #[must_use]
    pub const fn name(self) -> &'static str {
        self.row().1
    }

    /// 表の位置。
    #[must_use]
    pub const fn slot(self) -> usize {
        self.row().0
    }
}

/// 記憶 `memory`・位置 `offset` の読み書きの種類。
fn memory_kind(memory: u32, offset: u64) -> Kind {
    // レジスタ・EIP・EFLAGS の欄は FS・GS の基底の手前まで。
    match (memory, offset < u64::from(sake_wasm::abi::FS_BASE)) {
        (0, true) => Kind::State,
        (0, false) => Kind::Abi,
        (_, _) => Kind::Guest,
    }
}

/// 命令の種類。`imports` は import した関数の名前 (関数の番号の順)。
///
/// # 契約
/// - 後: 命令 `op` の種類 (import の `flags` の呼び出しは Flags、他の import の呼び出しは Helper、末尾呼び出しは Chain) @test(the_census_sorts_each_operator_into_its_kind)
pub(super) fn kind(op: &Operator<'_>, imports: &[&str]) -> Kind {
    if let Some((memory, offset)) = memarg(op) {
        return memory_kind(memory, offset);
    }
    if let Operator::Call { function_index } = op {
        return match usize::try_from(*function_index).ok().and_then(|at| imports.get(at)) {
            Some(&"flags") => Kind::Flags,
            Some(_) => Kind::Helper,
            None => Kind::Other,
        };
    }
    if matches!(op, Operator::ReturnCall { .. } | Operator::ReturnCallIndirect { .. }) {
        return Kind::Chain;
    }
    if matches!(op, Operator::LocalGet { .. } | Operator::LocalSet { .. } | Operator::LocalTee { .. }) {
        return Kind::Local;
    }
    if matches!(op, Operator::I32Const { .. } | Operator::I64Const { .. }) {
        return Kind::Const;
    }
    if matches!(
        op,
        Operator::Block { .. } | Operator::Loop { .. } | Operator::If { .. } | Operator::Else | Operator::End | Operator::Br { .. } | Operator::BrIf { .. } | Operator::BrTable { .. } | Operator::Return | Operator::Unreachable | Operator::Nop
    ) {
        return Kind::Control;
    }
    if alu(op) {
        return Kind::Alu;
    }
    if float(op) {
        return Kind::Float;
    }
    if simd(op) {
        return Kind::Simd;
    }
    Kind::Other
}

/// 読み書きの命令なら、その記憶と位置。
pub(super) const fn memarg(op: &Operator<'_>) -> Option<(u32, u64)> {
    let (Operator::I32Load { memarg } | Operator::I32Load8U { memarg } | Operator::I32Load8S { memarg } | Operator::I32Load16U { memarg } | Operator::I32Load16S { memarg } | Operator::I64Load { memarg } | Operator::I64Load16U { memarg } | Operator::F64Load { memarg } | Operator::I32Store { memarg } | Operator::I32Store8 { memarg } | Operator::I32Store16 { memarg } | Operator::I64Store { memarg } | Operator::F64Store { memarg } | Operator::V128Load { memarg } | Operator::V128Store { memarg } | Operator::V128Load32Zero { memarg } | Operator::V128Load64Zero { memarg } | Operator::V128Store32Lane { memarg, .. } | Operator::V128Store64Lane { memarg, .. }) = op else {
        return None;
    };
    match memarg.target {
        wasmparser::MemArgTarget::Memory(memory) => Some((memory, memarg.offset)),
        wasmparser::MemArgTarget::Array(_) => None,
    }
}
