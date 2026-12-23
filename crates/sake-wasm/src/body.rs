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

use std::borrow::Cow;

use wasm_encoder::{Encode, Instruction, MemArg, MemArgTarget};

/// 関数の本体の命令の符号。
#[derive(Debug, Default)]
pub struct Body {
    bytes: Vec<u8>,
    /// 開いている構造 (block・loop・if) の数。
    depth: u32,
    /// 最適化の段だけ、i32 の局所変数を初めて参照する順に割り当て直す。
    locals: Option<Locals>,
}

/// 引数 0 と i64 の局所変数 1 は固定する。i32 の局所変数を詰めた後、
/// それに続く型の局所変数の即値を補正する。
#[derive(Debug)]
struct Locals {
    ranks: Vec<u32>,
    used: u32,
    tail: Vec<(usize, u32)>,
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
        Body { bytes: Vec::with_capacity(bytes), depth: 0, locals: None }
    }

    /// 最適化の先頭で、この関数の i32 の局所変数の数を決める。
    /// 領域内のブロックも同じ割り当てを使い続ける。
    pub(crate) fn compact_locals(&mut self, count: u32) {
        if self.locals.is_none() && self.bytes.is_empty()
            && let Ok(count) = usize::try_from(count)
        {
            self.locals = Some(Locals { ranks: vec![0; count], used: 0, tail: Vec::new() });
        }
    }

    /// i32 の局所変数の宣言数と、続く型の即値を確定した本体を返す。
    /// 後続の型を参照しない場合は元のバイト列をそのまま使う。
    pub(crate) fn compact_i32_locals(&self, count: u32) -> Option<(Cow<'_, [u8]>, u32)> {
        let locals = self.locals.as_ref()?;
        let used = locals.used.max(1).min(count);
        let removed = count.checked_sub(used)?;
        if removed == 0 || locals.tail.is_empty() {
            return Some((Cow::Borrowed(&self.bytes), used));
        }
        let mut out = Vec::with_capacity(self.bytes.len());
        let mut from = 0usize;
        for &(at, index) in &locals.tail {
            out.extend_from_slice(self.bytes.get(from..at)?);
            unsigned(&mut out, u64::from(index.checked_sub(removed)?));
            from = at.checked_add(usize::try_from(unsigned_len(u64::from(index))).ok()?)?;
        }
        out.extend_from_slice(self.bytes.get(from..)?);
        Some((Cow::Owned(out), used))
    }

    /// 命令を一つ足す。
    ///
    /// # 契約
    /// - 後: 命令 `instruction` の符号 (wasm_encoder と同じバイト列) を末尾へ足し、block・loop・if なら開いている構造を一つ増やし、end なら一つ減らす @test(the_body_encodes_like_wasm_encoder)
    /// - 変える: self.bytes, self.depth, self.locals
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
    /// - 変える: self.bytes, self.locals
    fn encode_one(&mut self, instruction: &Instruction<'_>) {
        if let Some((opcode, index)) = local_op(instruction) {
            self.bytes.push(opcode);
            let index = self.local_index(index);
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

    /// 局所変数の番号を最初の使用順に詰め、後続の型の即値位置を記録する。
    fn local_index(&mut self, index: u32) -> u32 {
        if index < 2 {
            return index;
        }
        let Some(locals) = self.locals.as_mut() else { return index };
        if let Some(rank) = usize::try_from(index.saturating_sub(2)).ok().and_then(|at| locals.ranks.get_mut(at)) {
            if *rank == 0 {
                locals.used = locals.used.saturating_add(1);
                *rank = locals.used.saturating_add(1);
            }
            *rank
        } else {
            locals.tail.push((self.bytes.len(), index));
            index
        }
    }

    /// メモリの読み書きの命令 `opcode` を、即値 `memarg` (順序の指定の無い、記憶の読み書き) で足す。
    /// 他の即値なら足さずに偽。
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
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(crate) const fn depth(&self) -> u32 {
        self.depth
    }

    /// 命令を順に足す。
    pub(crate) fn extend<'a>(&mut self, instructions: impl IntoIterator<Item = Instruction<'a>>) {
        for instruction in instructions {
            self.push(instruction);
        }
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


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unused_i32_locals_are_removed_without_changing_other_operands() {
        let mut body = Body::with_capacity(32);
        body.compact_locals(300);
        body.extend([Instruction::LocalGet(0), Instruction::LocalGet(1), Instruction::LocalGet(200),
            Instruction::I32Const(130), Instruction::LocalSet(129), Instruction::LocalTee(200),
            Instruction::LocalGet(302), Instruction::Return]);
        // get 0, get 1, get 2, const 130 (signed LEB), set 3,
        // tee 2, get 4 (the next type group), return.
        let expected = [0x20, 0, 0x20, 1, 0x20, 2, 0x41, 0x82, 1, 0x21, 3, 0x22, 2, 0x20, 4, 0x0f];
        let (bytes, count) = body.compact_i32_locals(300).unwrap();
        assert_eq!(count, 2);
        assert_eq!(bytes, expected.as_slice());
    }

    #[test]
    fn compaction_reuses_the_same_slots_across_region_parts() {
        let mut body = Body::with_capacity(32);
        body.compact_locals(300);
        body.push(Instruction::LocalGet(200));
        body.compact_locals(300);
        body.extend([Instruction::LocalSet(129), Instruction::LocalGet(200)]);
        let mut expected = Body::default();
        expected.extend([Instruction::LocalGet(2), Instruction::LocalSet(3), Instruction::LocalGet(2)]);
        let (bytes, count) = body.compact_i32_locals(300).unwrap();
        assert_eq!(count, 2);
        assert!(matches!(bytes, Cow::Borrowed(_)));
        assert_eq!(bytes, expected.bytes());
    }
}
