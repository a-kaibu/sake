//! 書き出し途中の関数の本体: 命令を足すたびに、その場で Wasm の符号 (バイト列) にする。
//!
//! 命令の値 (`wasm_encoder::Instruction`、一つ数十バイト) の列を作ってから最後に符号にすると、列を
//! 伸ばす確保と写し、最後の符号化、列を捨てる手間が翻訳の時間の大きな部分を占めた
//! (docs/measurements.md「翻訳器の確保を減らす」)。符号は一命令あたり数バイトである。
//!
//! 局所変数・定数・状態の記憶の読み書き (翻訳したコードの命令の殆ど) は、ここで直に符号にする
//! (`wasm_encoder` の LEB128 は一つの数に数十命令かかった、docs/measurements.md「module の頭を一度だけ
//! 作る」)。それ以外の命令は `wasm_encoder` が符号にする。どちらでも符号は同じ (試験
//! `body::the_body_encodes_like_wasm_encoder`)。

use wasm_encoder::{Encode, Instruction, MemArg, MemArgTarget};

/// 関数の本体の命令の符号。
#[derive(Debug, Default)]
pub struct Body {
    bytes: Vec<u8>,
    /// 開いている構造 (block・loop・if) の数。
    depth: u32,
}

/// `value` を符号なしの LEB128 で `out` へ足す。
///
/// # 契約
/// - 後: `value` の符号なしの LEB128 を `out` の末尾へ足す (unsigned_len バイト) @test(the_body_encodes_like_wasm_encoder)
/// - 変える: out
///
/// 篩型で絞らない: 整数はどの値でも (符号へ写すだけ)
#[flux_rs::spec(fn(&mut Vec<u8>, u64) -> ())]
pub(crate) fn unsigned(out: &mut Vec<u8>, value: u64) {
    let mut rest = value;
    loop {
        let low = u8::try_from(rest & 0x7F).unwrap_or(0);
        rest = rest.wrapping_shr(7);
        if rest == 0 {
            out.push(low);
            return;
        }
        out.push(low | 0x80);
    }
}

/// `value` を符号つきの LEB128 で `out` へ足す。
///
/// # 契約
/// - 後: `value` の符号つきの LEB128 (最も短い形) を `out` の末尾へ足す
/// - 変える: out
///
/// 篩型で絞らない: 整数はどの値でも (符号へ写すだけ)
#[flux_rs::spec(fn(&mut Vec<u8>, i64) -> ())]
fn signed(out: &mut Vec<u8>, value: i64) {
    let mut rest = value;
    loop {
        let low = u8::try_from(rest & 0x7F).unwrap_or(0);
        rest = rest.wrapping_shr(7);
        let sign = low & 0x40 != 0;
        if (rest == 0 && !sign) || (rest == -1 && sign) {
            out.push(low);
            return;
        }
        out.push(low | 0x80);
    }
}

/// `value` の符号なしの LEB128 のバイト数。
///
/// # 契約
/// - 後: `value` の符号なしの LEB128 のバイト数 (1 から 10)
///
/// 篩型で絞らない: 1 から 10 の収まりは繰り返しの回数で決まり、Flux は繰り返しの中身を追えない
#[flux_rs::spec(fn(u64) -> u64)]
pub(crate) const fn unsigned_len(value: u64) -> u64 {
    let mut rest = value.wrapping_shr(7);
    let mut len = 1u64;
    while rest != 0 {
        rest = rest.wrapping_shr(7);
        len = len.saturating_add(1);
    }
    len
}

/// 局所変数の命令の命令の番号と局所変数の番号。
///
/// # 契約
/// - 拒む: 局所変数の命令でなければ `None`
/// - 後: LocalGet・LocalSet・LocalTee の (命令の番号, 局所変数の番号)
///
/// 篩型で絞らない: 整数を受け取らず返さない (命令の番号と即値を読むだけ)
#[flux_rs::spec(fn(&Instruction) -> Option<(u8, u32)>)]
const fn local_op(instruction: &Instruction<'_>) -> Option<(u8, u32)> {
    if let Instruction::LocalGet(index) = instruction {
        return Some((0x20, *index));
    }
    if let Instruction::LocalSet(index) = instruction {
        return Some((0x21, *index));
    }
    if let Instruction::LocalTee(index) = instruction {
        return Some((0x22, *index));
    }
    None
}

/// メモリの読み書きの命令の命令の番号と即値。
///
/// # 契約
/// - 拒む: 直に符号にする i32 の読み書きの命令でなければ `None`
/// - 後: (命令の番号, 即値)
///
/// 篩型で絞らない: 整数を受け取らず返さない (命令の番号と即値を読むだけ)
#[flux_rs::spec(fn(&Instruction) -> Option<(u8, MemArg)>)]
const fn memory_op(instruction: &Instruction<'_>) -> Option<(u8, MemArg)> {
    if let Instruction::I32Load(memarg) = instruction {
        return Some((0x28, *memarg));
    }
    if let Instruction::I32Load8U(memarg) = instruction {
        return Some((0x2D, *memarg));
    }
    if let Instruction::I32Load16U(memarg) = instruction {
        return Some((0x2F, *memarg));
    }
    if let Instruction::I32Store(memarg) = instruction {
        return Some((0x36, *memarg));
    }
    if let Instruction::I32Store8(memarg) = instruction {
        return Some((0x3A, *memarg));
    }
    if let Instruction::I32Store16(memarg) = instruction {
        return Some((0x3B, *memarg));
    }
    None
}

impl Body {
    /// 符号 `bytes` バイトの分を初めから取った、空の本体。
    ///
    /// # 契約
    /// - 後: 符号 `bytes` バイトの分を初めから取った空の本体 (開いている構造は 0) @test(the_body_encodes_like_wasm_encoder)
    #[must_use]
    ///
    /// 篩型で絞らない: 大きさはどの値でも (確保の量だけ)
    #[flux_rs::spec(fn(usize) -> Body)]
    pub fn with_capacity(bytes: usize) -> Body {
        Body { bytes: Vec::with_capacity(bytes), depth: 0 }
    }

    /// 命令を一つ足す。
    ///
    /// # 契約
    /// - 後: 命令 `instruction` の符号 (wasm_encoder と同じバイト列) を末尾へ足し、block・loop・if なら開いている構造を一つ増やし、end なら一つ減らす @test(the_body_encodes_like_wasm_encoder)
    /// - 変える: self.bytes, self.depth
    pub fn push(&mut self, instruction: Instruction<'_>) {
        if matches!(instruction, Instruction::Block(_) | Instruction::Loop(_) | Instruction::If(_)) {
            self.depth = self.depth.saturating_add(1);
        } else if matches!(instruction, Instruction::End) {
            self.depth = self.depth.saturating_sub(1);
        }
        self.encode_one(&instruction);
    }

    /// 命令を一つ符号にして足す。よく使う命令は直に符号にし、他は `wasm_encoder` が符号にする。
    ///
    /// # 契約
    /// - 後: 命令 `instruction` の符号 (wasm_encoder と同じバイト列) を末尾へ足す。局所変数・定数・end・記憶の読み書きの命令は直に符号にする @test(the_body_encodes_like_wasm_encoder)
    /// - 変える: self.bytes
    fn encode_one(&mut self, instruction: &Instruction<'_>) {
        if let Some((opcode, index)) = local_op(instruction) {
            self.bytes.push(opcode);
            unsigned(&mut self.bytes, u64::from(index));
            return;
        }
        if let Instruction::I32Const(value) = instruction {
            self.bytes.push(0x41);
            signed(&mut self.bytes, i64::from(*value));
            return;
        }
        if let Instruction::I64Const(value) = instruction {
            self.bytes.push(0x42);
            signed(&mut self.bytes, *value);
            return;
        }
        if matches!(instruction, Instruction::End) {
            self.bytes.push(0x0B);
            return;
        }
        if let Some((opcode, memarg)) = memory_op(instruction)
            && self.memory(opcode, memarg)
        {
            return;
        }
        instruction.encode(&mut self.bytes);
    }

    /// メモリの読み書きの命令 `opcode` を、即値 `memarg` (順序の指定の無い、記憶の読み書き) で足す。
    /// 他の即値なら足さずに偽。
    ///
    /// # 契約
    /// - 後: 順序の指定の無い記憶の読み書きなら命令 `opcode` と即値 `memarg` の符号を足して真、他は何も足さずに偽
    /// - 変える: self.bytes
    ///
    /// 篩型で絞らない: 番号はどの値でも (合わなければ足さず偽)
    #[flux_rs::spec(fn(&mut Self, u8, MemArg) -> bool)]
    fn memory(&mut self, opcode: u8, memarg: MemArg) -> bool {
        let MemArgTarget::Memory(index) = memarg.target else { return false };
        if memarg.ordering.is_some() {
            return false;
        }
        self.bytes.push(opcode);
        if index == 0 {
            unsigned(&mut self.bytes, u64::from(memarg.align));
        } else {
            unsigned(&mut self.bytes, u64::from(memarg.align | 0x40));
            unsigned(&mut self.bytes, u64::from(index));
        }
        unsigned(&mut self.bytes, memarg.offset);
        true
    }

    /// 開いている構造の数 (関数の本体そのものは数えない)。
    ///
    /// # 契約
    /// - 後: 開いている構造の数 (関数の本体そのものは数えない)
    ///
    /// 篩型で絞らない: 構造の数はどの値でも (書いた命令で決まる)
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(crate) const fn depth(&self) -> u32 {
        self.depth
    }

    /// 命令を順に足す。
    ///
    /// # 契約
    /// - 後: 命令を順に push する
    /// - 変える: self.bytes, self.depth
    pub(crate) fn extend<'a>(&mut self, instructions: impl IntoIterator<Item = Instruction<'a>>) {
        for instruction in instructions {
            self.push(instruction);
        }
    }

    /// 別の本体の命令を、その後に足す。
    ///
    /// # 契約
    /// - 後: 別の本体 `other` の符号を末尾へ足し、その開いている構造の数を足す
    /// - 変える: self.bytes, self.depth
    pub(crate) fn append(&mut self, other: &Body) {
        self.bytes.extend_from_slice(&other.bytes);
        self.depth = self.depth.saturating_add(other.depth);
    }

    /// 命令の符号。
    ///
    /// # 契約
    /// - 後: 足した命令の符号 @test(the_body_encodes_like_wasm_encoder)
    #[must_use]
    ///
    /// 篩型で絞らない: バイト列はどの長さでも (読み出すだけ)
    #[flux_rs::spec(fn(&Self) -> &[u8])]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}
