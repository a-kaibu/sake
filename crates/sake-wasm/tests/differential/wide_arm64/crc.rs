//! CRC32 の直接の XOR 木と従来のバイト単位の SSA を同じ writer で比べる。

use sake_arm64::{Cpu, Nzcv, Size};
use sake_harness::wide::Case;
use sake_arm64::alu::crc32;
use sake_arm64::inst::{CrcPoly, MemSize};
use sake_ssa::arm64::{Arm64, Block, Input};
use sake_ssa::ir::{Bin, Node, NodeOf, Value};
use sake_ssa::simplify::simplify;
use sake_wasm::abi::Code;
use sake_wasm::wide::{head::Head, module};
use wasmi::Engine;

use super::{program, x};
use super::super::wide_module::{Loaded, Table, compare, lifted};

fn append(block: &mut Block, node: NodeOf<Arm64>) -> Value {
    let result = Value::at(block.nodes.len()).unwrap();
    block.nodes.push(node);
    result
}

fn constant_op(block: &mut Block, op: Bin, value: Value, constant: u64) -> Value {
    let constant = append(block, Node::Const(constant));
    append(block, Node::Bin(op, value, constant))
}

/// #2434 のバイト単位の形を同じ入口と statepoint に戻す。直接の木は簡約が消す。
fn bytewise(block: &Block, poly: CrcPoly, width: MemSize) -> Block {
    let mut old = block.clone();
    let register = |number| {
        let input = Input::X(sake_arm64::Index::new(number).unwrap());
        Value::at(block.nodes.iter().position(|node| *node == Node::Input(input)).unwrap()).unwrap()
    };
    let (crc, source) = (register(1), register(2));
    let mut residue = constant_op(&mut old, Bin::And, crc, 0xFFFF_FFFF);
    let coefficients = [1, 2, 4, 8, 16, 32, 64, 128].map(|value| u64::from(crc32(poly, MemSize::B1, 0, value)));
    for shift in (0..width.span().bytes()).map(|byte| byte.wrapping_mul(8)) {
        let shifted = constant_op(&mut old, Bin::Shr, source, shift);
        let low = constant_op(&mut old, Bin::And, shifted, 255);
        let data = append(&mut old, Node::Bin(Bin::Xor, residue, low));
        let next = constant_op(&mut old, Bin::Shr, data, 8);
        residue = (0u64..).zip(coefficients).fold(next, |sum, (index, coefficient)| {
            let sign = constant_op(&mut old, Bin::Shl, data, 63u64.wrapping_sub(index));
            let choice = constant_op(&mut old, Bin::Sar, sign, 63);
            let term = constant_op(&mut old, Bin::And, choice, coefficient);
            append(&mut old, Node::Bin(Bin::Xor, sum, term))
        });
    }
    let result = constant_op(&mut old, Bin::And, residue, 0xFFFF_FFFF);
    old.steps.first_mut().unwrap().after.x[0] = result;
    simplify(&old)
}

fn operators(bytes: &[u8]) -> usize {
    wasmparser::Parser::new(0).parse_all(bytes).filter_map(|item| {
        if let wasmparser::Payload::CodeSectionEntry(body) = item.unwrap() {
            Some(body.get_operators_reader().unwrap().into_iter().map(Result::unwrap).count())
        } else {
            None
        }
    }).sum()
}

/// CRC の入力と、変えてはいけない条件フラグ。
fn inputs(case: &mut Case<Cpu>, crc: u64, value: u64, flags: u32) {
    case.cpu.set(x(1), Size::X, crc);
    case.cpu.set(x(2), Size::X, value);
    case.cpu.nzcv = Nzcv::from_bits(flags);
}

/// 直接の形の大きさと演算数を同じ writer と簡約で作った旧の形より小さくし、実行も照合する。
#[test]
fn arm64_direct_crc_is_smaller_and_matches_reference() {
    let (engine, head) = (Engine::default(), Head::new());
    let mut smaller = true;
    for (word, poly, width) in [
        (0x1AC2_4820u32, CrcPoly::Ieee, MemSize::B4), (0x9AC2_4C20, CrcPoly::Ieee, MemSize::B8),
        (0x1AC2_5820, CrcPoly::Castagnoli, MemSize::B4), (0x9AC2_5C20, CrcPoly::Castagnoli, MemSize::B8),
    ] {
        let mut case = program(&[word], 0);
        let entry = lifted::<Arm64>(&case);
        assert_eq!(entry.steps.len(), 1);
        let direct = simplify(&entry);
        let old = bytewise(&entry, poly, width);
        let direct_wasm = module::<Arm64>(&head, core::slice::from_ref(&direct)).unwrap();
        let old_wasm = module::<Arm64>(&head, core::slice::from_ref(&old)).unwrap();
        let (old_ops, direct_ops) = (operators(&old_wasm), operators(&direct_wasm));
        println!("CRC {word:08x} module bytes {} -> {}, operators {old_ops} -> {direct_ops}", old_wasm.len(), direct_wasm.len());
        if let Some(directory) = std::env::var_os("SAKE_CRC_MODULE_DIR").filter(|path| !path.is_empty()) {
            let directory = std::path::PathBuf::from(directory);
            std::fs::create_dir_all(&directory).unwrap();
            std::fs::write(directory.join(format!("{word:08x}-bytewise.wasm")), &old_wasm).unwrap();
            std::fs::write(directory.join(format!("{word:08x}-direct.wasm")), &direct_wasm).unwrap();
        }
        // Actual generated-code timing favors the old IEEE 32-bit path.
        smaller &= if word == 0x1AC2_4820 {
            direct_wasm.len() <= old_wasm.len() && direct_ops <= old_ops
        } else {
            direct_wasm.len() < old_wasm.len() && direct_ops < old_ops
        };
        let (mut old_loaded, mut direct_loaded) = (Loaded::new(&engine, &head, &old, &case, Table::Empty), Loaded::new(&engine, &head, &direct, &case, Table::Empty));
        for (crc, value, flags) in [(0, 0, 0), (u64::MAX, u64::MAX, 15), (0xFEDC_BA98_7654_3210, 0x0123_4567_89AB_CDEF, 5), (0, 1 << 63, 10)] {
            inputs(&mut case, crc, value, flags);
            assert_eq!(compare("bytewise CRC", &mut old_loaded, &old, &case, 1), (Code::Next, 1));
            assert_eq!(compare("direct CRC", &mut direct_loaded, &direct, &case, 1), (Code::Next, 1));
        }
    }
    assert!(smaller, "selected direct CRC modules must shrink; IEEE B4 must not grow");
}

/// 同じレジスタを使う組とゼロレジスタ、変えてはいけない NZCV も含める。
#[test]
fn arm64_crc_register_aliases_and_flags_match_reference() {
    let (engine, head) = (Engine::default(), Head::new());
    for base in [0x1AC0_4800u32, 0x9AC0_4C00, 0x1AC0_5800, 0x9AC0_5C00] {
        for (rd, rn, rm) in [(0, 1, 2), (1, 1, 2), (2, 1, 2), (0, 1, 1), (1, 1, 1), (31, 1, 2), (0, 31, 2), (0, 1, 31), (0, 31, 31)] {
            let word = base | (rm << 16) | (rn << 5) | rd;
            let mut case = program(&[word], 0);
            let block = simplify(&lifted::<Arm64>(&case));
            assert_eq!(block.steps.len(), 1);
            let mut loaded = Loaded::new(&engine, &head, &block, &case, Table::Empty);
            for (crc, value, flags) in [(0, 0, 15), (u64::MAX, u64::MAX, 10), (0xFEDC_BA98_7654_3210, 0x0123_4567_89AB_CDEF, 5), (0, 1 << 63, 0)] {
                inputs(&mut case, crc, value, flags);
                assert_eq!(compare("CRC alias", &mut loaded, &block, &case, 1), (Code::Next, 1), "{word:#x}");
            }
        }
    }
}
