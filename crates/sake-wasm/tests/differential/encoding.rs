//! 符号の試験: 翻訳器が自分で書く Wasm の符号 (命令の本体 [`Body`]、module の頭 [`Head`] の後の code
//! section) が、`wasm_encoder` の符号と一バイトも違わない。

use sake_cpu::exec::BlockLimit;
use proptest::prelude::*;
use wasm_encoder::{BlockType, CodeSection, Encode, Function, Instruction, MemArg, MemArgTarget, ValType};

use sake_wasm::body::Body;
use sake_wasm::head::Head;

use super::harness::{CODE, case, x87_case};

/// 即値 `offset`・`align`・記憶 `memory` の読み書きの即値。
fn memarg(offset: u32, align: u32, memory: u32) -> MemArg {
    MemArg { offset: u64::from(offset), align, target: MemArgTarget::Memory(memory), ordering: None }
}

/// 種 `kind` と値から命令を一つ作る (翻訳器が直に符号にする命令の全てと、`wasm_encoder` に任せる命令)。
fn instruction(kind: u8, value: u32, wide: i64, align: u32, memory: u32) -> Instruction<'static> {
    let arg = memarg(value, align, memory);
    match kind % 16 {
        0 => Instruction::LocalGet(value),
        1 => Instruction::LocalSet(value),
        2 => Instruction::LocalTee(value),
        3 => Instruction::I32Const(value.cast_signed()),
        4 => Instruction::I64Const(wide),
        5 => Instruction::I32Load(arg),
        6 => Instruction::I32Load8U(arg),
        7 => Instruction::I32Load16U(arg),
        8 => Instruction::I32Store(arg),
        9 => Instruction::I32Store8(arg),
        10 => Instruction::I32Store16(arg),
        11 => Instruction::End,
        12 => Instruction::BrIf(value),
        13 => Instruction::Block(BlockType::Empty),
        14 => Instruction::I64Load(arg),
        _ => Instruction::I32Add,
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 4000, ..ProptestConfig::default() })]

    /// 命令の列を [`Body`] に足した符号は、`wasm_encoder` が同じ命令を符号にしたものと同じ。
    #[test]
    fn the_body_encodes_like_wasm_encoder(
        list in proptest::collection::vec((any::<u8>(), any::<u32>(), any::<i64>(), 0u32..4, 0u32..3), 1..20),
    ) {
        let mut body = Body::default();
        let mut expected = Vec::new();
        for (kind, value, wide, align, memory) in list {
            instruction(kind, value, wide, align, memory).encode(&mut expected);
            body.push(instruction(kind, value, wide, align, memory));
        }
        prop_assert_eq!(body.bytes(), expected.as_slice());
    }
}

/// 無作為な命令の列を最適化の段で訳した module は、頭 [`Head`] の後に、`wasm_encoder` が同じ局所変数と
/// 本体から作る code section を続けたものと同じ。
#[test]
fn a_block_module_is_the_head_and_a_code_section_like_wasm_encoder() {
    let heads = [Head::new(sake_wasm::head::Imports::Memory), Head::new(sake_wasm::head::Imports::Float)];
    let mut modules = 0u32;
    for seed in 0..600u64 {
        let count = 1usize.wrapping_add(usize::try_from(seed % 40).unwrap());
        let head = &heads[usize::from(seed % 4 == 3)];
        let mut ram = if seed % 4 < 2 { case(seed, count, false) } else { x87_case(seed, count) }.ram;
        let block = sake_ssa::simplify::simplify(&sake_ssa::lift::lift(&mut ram, CODE, None, BlockLimit::MAX));
        let Some(wasm) = sake_wasm::tier::module(head, &block) else { continue };
        assert!(wasm.starts_with(head.bytes()), "種 {seed}");
        let mut code = CodeSection::new();
        for payload in wasmparser::Parser::new(0).parse_all(&wasm) {
            let wasmparser::Payload::CodeSectionEntry(entry) = payload.unwrap() else { continue };
            let locals: Vec<(u32, ValType)> = entry
                .get_locals_reader()
                .unwrap()
                .into_iter()
                .map(|local| {
                    let (count, ty) = local.unwrap();
                    let ty = match ty {
                        wasmparser::ValType::I32 => ValType::I32,
                        wasmparser::ValType::I64 => ValType::I64,
                        wasmparser::ValType::F32 => ValType::F32,
                        wasmparser::ValType::F64 => ValType::F64,
                        wasmparser::ValType::V128 => ValType::V128,
                        other @ wasmparser::ValType::Ref(_) => panic!("種 {seed}: 局所変数の型 {other:?} は使わない"),
                    };
                    (count, ty)
                })
                .collect();
            let mut function = Function::new(locals);
            let operators = entry.get_operators_reader().unwrap().get_binary_reader();
            let start = usize::try_from(operators.original_position()).unwrap();
            function.raw(wasm[start..usize::try_from(entry.range().end).unwrap()].iter().copied());
            code.function(&function);
        }
        let mut expected = head.bytes().to_vec();
        expected.push(10);
        code.encode(&mut expected);
        assert!(wasm == expected, "種 {seed}");
        modules = modules.wrapping_add(1);
    }
    assert!(modules > 400, "module が {modules} 個");
}
