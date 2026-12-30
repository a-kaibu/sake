//! PMULL の広げた要素の上位 8 ビットが 0 であることを、旧の 16 段と実行で確かめる。

use sake_arm64::{Nzcv, Vreg};
use sake_cpu::inst::sse::{Lane, Shift};
use sake_ssa::arm64::{Arm64, Block, Input};
use sake_ssa::ir::{Node, V128, Value};
use sake_ssa::ir::vector::{Half, Packed, Short, Sign, VectorBin, VectorUn};
use sake_ssa::simplify::simplify;
use sake_wasm::abi::Code;
use sake_wasm::wide::{head::Head, module};
use wasmi::Engine;

use super::program;
use super::super::wide_module::{Loaded, Table, compare, lifted};

fn packed(block: &mut Block, operation: Packed) -> V128 {
    let output = Value::at(block.nodes.len()).unwrap();
    block.nodes.push(Node::Packed(operation));
    V128(output)
}

fn shift(block: &mut Block, op: Shift, value: V128, amount: u64) -> V128 {
    if amount == 0 {
        return value;
    }
    let by = Value::at(block.nodes.len()).unwrap();
    block.nodes.push(Node::Const(amount));
    packed(block, Packed::Shift(op, Lane::W, value, by))
}

fn widened(block: &Block, reg: u8, half: Half) -> V128 {
    let input = Node::Input(Input::V(Vreg::new(reg)));
    let input = V128(Value::at(block.nodes.iter().position(|node| *node == input).unwrap()).unwrap());
    let operation = Node::Packed(Packed::Un(VectorUn::Extend(Sign::Unsigned, half, Short::B), input));
    V128(Value::at(block.nodes.iter().position(|node| *node == operation).unwrap()).unwrap())
}

/// 値を 16 ビットに広げたあと、以前と同じ上位 8 ビットの項も足す形を作る。
fn sixteen_rounds(block: &Block, half: Half) -> Block {
    let mut old = block.clone();
    let (a, b) = (widened(block, 1, half), widened(block, 2, half));
    let mut product = old.steps.first().unwrap().after.v[0];
    for at in 8..16u64 {
        let top = shift(&mut old, Shift::Left, b, 15u64.wrapping_sub(at));
        let mask = shift(&mut old, Shift::Arithmetic, top, 15);
        let moved = shift(&mut old, Shift::Left, a, at);
        let term = packed(&mut old, Packed::Bin(VectorBin::And, [moved, mask]));
        product = packed(&mut old, Packed::Bin(VectorBin::Xor, [product, term]));
    }
    old.steps.first_mut().unwrap().after.v[0] = product;
    simplify(&old)
}

fn module_operators(bytes: &[u8]) -> usize {
    let mut count = 0usize;
    for payload in wasmparser::Parser::new(0).parse_all(bytes) {
        if let wasmparser::Payload::CodeSectionEntry(body) = payload.unwrap() {
            count = count.strict_add(body.get_operators_reader().unwrap().into_iter().map(Result::unwrap).count());
        }
    }
    count
}

/// すべてのバイトの組を、下位の組と上位の組の両方で実行する。
#[test]
fn arm64_pmull_omits_zero_high_terms() {
    let (engine, head) = (Engine::default(), Head::new());
    for (word, half, begin) in [(0x0E22_E020u32, Half::Low, 0usize), (0x4E22_E020, Half::High, 8)] {
        let mut case = program(&[word], 0);
        let entry = lifted::<Arm64>(&case);
        assert_eq!(entry.steps.len(), 1);
        let short = simplify(&entry);
        let old = sixteen_rounds(&entry, half);
        let new_bytes = module::<Arm64>(&head, core::slice::from_ref(&short)).unwrap();
        let old_bytes = module::<Arm64>(&head, core::slice::from_ref(&old)).unwrap();
        let (new_ops, old_ops) = (module_operators(&new_bytes), module_operators(&old_bytes));
        println!("PMULL {word:08x} bytes {} -> {}, operators {old_ops} -> {new_ops}", old_bytes.len(), new_bytes.len());
        if let Some(directory) = std::env::var_os("SAKE_CRC_MODULE_DIR").filter(|path| !path.is_empty()) {
            let directory = std::path::PathBuf::from(directory);
            std::fs::create_dir_all(&directory).unwrap();
            std::fs::write(directory.join(format!("pmull-{word:08x}-before.wasm")), &old_bytes).unwrap();
            std::fs::write(directory.join(format!("pmull-{word:08x}-after.wasm")), &new_bytes).unwrap();
        }
        assert!(new_bytes.len() < old_bytes.len() && new_ops < old_ops, "{word:#x} must shrink");
        let mut actual = Loaded::new(&engine, &head, &short, &case, Table::Empty);
        let mut before = Loaded::new(&engine, &head, &old, &case, Table::Empty);
        case.cpu.nzcv = Nzcv::from_bits(0b1010);
        for pair in (0..=u16::MAX).step_by(8) {
            let (mut n, mut m) = ([0xA5u8; 16], [0x5Au8; 16]);
            for (at, (left, right)) in n[begin..begin.strict_add(8)].iter_mut().zip(&mut m[begin..begin.strict_add(8)]).enumerate() {
                let [b, a] = pair.wrapping_add(u16::try_from(at).unwrap()).to_le_bytes();
                *left = a;
                *right = b;
            }
            case.cpu.set_vector(Vreg::new(1), u128::from_le_bytes(n));
            case.cpu.set_vector(Vreg::new(2), u128::from_le_bytes(m));
            assert_eq!(compare("PMULL eight rounds", &mut actual, &short, &case, 1), (Code::Next, 1), "{word:#x} {pair}");
            if pair == 0 || pair == 0x7FF8 || pair == 0xFFF8 {
                assert_eq!(compare("PMULL sixteen rounds", &mut before, &old, &case, 1), (Code::Next, 1));
            }
        }
    }
}

/// 出力と入力が同じレジスタでも、上位・下位の組を間違えない。
#[test]
fn arm64_pmull_aliases_match_reference() {
    let (engine, head) = (Engine::default(), Head::new());
    for base in [0x0E20_E000u32, 0x4E20_E000] {
        for (rd, rn, rm) in [(0u32, 1, 2), (1, 1, 2), (2, 1, 2), (0, 1, 1), (1, 1, 1)] {
            let word = base | (rm << 16) | (rn << 5) | rd;
            let mut case = program(&[word], 0);
            case.cpu.nzcv = Nzcv::from_bits(0b0101);
            case.cpu.set_vector(Vreg::new(0), u128::MAX);
            case.cpu.set_vector(Vreg::new(1), 0xFEDC_BA98_7654_3210_0123_4567_89AB_CDEF);
            case.cpu.set_vector(Vreg::new(2), 0x0123_4567_89AB_CDEF_FEDC_BA98_7654_3210);
            let block = simplify(&lifted::<Arm64>(&case));
            assert_eq!(block.steps.len(), 1);
            let mut actual = Loaded::new(&engine, &head, &block, &case, Table::Empty);
            assert_eq!(compare("PMULL alias", &mut actual, &block, &case, 1), (Code::Next, 1), "{word:#x}");
        }
    }
}
