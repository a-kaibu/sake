//! 書き出し途中の関数の本体: 命令を足すたびに、その場で Wasm の符号 (バイト列) にする。
//!
//! 命令の値 (`wasm_encoder::Instruction`、一つ数十バイト) の列を作ってから最後に符号にすると、列を
//! 伸ばす確保と写し、最後の符号化、列を捨てる手間が翻訳の時間の大きな部分を占めた
//! (docs/measurements.md「翻訳器の確保を減らす」)。符号は一命令あたり数バイトである。

use wasm_encoder::{Encode, Instruction};

/// 関数の本体の命令の符号。
#[derive(Debug, Default)]
pub(crate) struct Body {
    bytes: Vec<u8>,
    /// 開いている構造 (block・loop・if) の数。
    depth: u32,
}

impl Body {
    /// 命令を一つ足す。
    pub(crate) fn push(&mut self, instruction: Instruction<'_>) {
        if matches!(instruction, Instruction::Block(_) | Instruction::Loop(_) | Instruction::If(_)) {
            self.depth = self.depth.saturating_add(1);
        } else if matches!(instruction, Instruction::End) {
            self.depth = self.depth.saturating_sub(1);
        }
        instruction.encode(&mut self.bytes);
    }

    /// 開いている構造の数 (関数の本体そのものは数えない)。
    pub(crate) const fn depth(&self) -> u32 {
        self.depth
    }

    /// 命令を順に足す。
    pub(crate) fn extend<'a>(&mut self, instructions: impl IntoIterator<Item = Instruction<'a>>) {
        for instruction in instructions {
            self.push(instruction);
        }
    }

    /// 別の本体の命令を、その後に足す。
    pub(crate) fn append(&mut self, other: &Body) {
        self.bytes.extend_from_slice(&other.bytes);
        self.depth = self.depth.saturating_add(other.depth);
    }

    /// 命令の符号。
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}
