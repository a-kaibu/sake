//! 一語の回転を実際の機械語から作り、参照実行器と照合する。
use sake_arm64::{Gpr, Index, Size};
use sake_harness::wide::{Case, Guest};
use sake_ssa::arm64::Arm64;
use sake_ssa::ir::{Bin, Block, Node};
use sake_ssa::simplify::simplify;
use sake_ssa::x64::X64;
use sake_wasm::abi::Code;
use sake_wasm::wide::{dispatch::Arch, head::Head, module};
use sake_x64::Reg;
use wasmparser::{Operator, Parser, Payload};
use wasmi::Engine;

use super::{Loaded, Table, compare, lifted};

const VALUES: [u64; 7] = [0, 1, 0x80, 0x8000_0000, 1 << 63, u64::MAX, 0x8123_4567_89AB_CDEF];
const COUNTS: [u64; 9] = [0, 1, 13, 31, 32, 63, 64, 65, u64::MAX];

/// module のバイト数、命令数と、指定された一バイトの命令の数。
pub(super) fn counted_operators<I: Arch<Word = u64>>(head: &Head, block: &Block<I>, selected: impl Fn(&Operator<'_>) -> bool) -> [usize; 3] {
    let wasm = module::<I>(head, core::slice::from_ref(block)).unwrap();
    wasmparser::Validator::new().validate_all(&wasm).unwrap();
    let mut tally = [wasm.len(), 0, 0];
    for payload in Parser::new(0).parse_all(&wasm) {
        let Payload::CodeSectionEntry(body) = payload.unwrap() else { continue };
        let mut reader = body.get_operators_reader().unwrap();
        while !reader.eof() {
            let start = reader.original_position();
            let op = reader.read().unwrap();
            tally[1] = tally[1].strict_add(1);
            if selected(&op) {
                assert_eq!(reader.original_position().strict_sub(start), 1);
                tally[2] = tally[2].strict_add(1);
            }
        }
    }
    tally
}

/// module のバイト数、命令数、回転の数。
fn metrics<I: Arch<Word = u64>>(head: &Head, block: &Block<I>) -> [usize; 3] {
    counted_operators(head, block, |op| matches!(op, Operator::I64Rotl | Operator::I64Rotr))
}

fn check<I: Arch<Word = u64, Cpu: Guest>>(case: &mut Case<I::Cpu>, expected: usize, steps: u64, set: impl Fn(&mut I::Cpu, u64, u64)) {
    let (engine, head) = (Engine::default(), Head::new());
    let raw = lifted::<I>(case);
    assert_eq!(u64::try_from(raw.steps.len()).unwrap(), steps);
    for block in [&raw, &simplify(&raw)] {
        assert_eq!(metrics(&head, block)[2], expected);
        let mut loaded = Loaded::new(&engine, &head, block, case, Table::Empty);
        for value in VALUES {
            for count in COUNTS {
                set(&mut case.cpu, value, count);
                assert_eq!(compare("回転", &mut loaded, block, case, steps.strict_sub(1)), (Code::Short, 0));
                assert_eq!(compare("回転", &mut loaded, block, case, steps), (Code::Next, steps));
            }
        }
    }
}

#[test]
fn x64_word_rotates_match_the_reference() {
    // rol/ror rax,cl; rol/ror rax,13; rol eax,cl.
    for (bytes, expected) in [
        (&[0x48, 0xD3, 0xC0, 0xEB, 0][..], 1),
        (&[0x48, 0xD3, 0xC8, 0xEB, 0], 1),
        (&[0x48, 0xC1, 0xC0, 13, 0xEB, 0], 1),
        (&[0x48, 0xC1, 0xC8, 13, 0xEB, 0], 1),
        (&[0xD3, 0xC0, 0xEB, 0], 0),
    ] {
        let mut case = crate::wide::program(bytes, 0);
        check::<X64>(&mut case, expected, 2, |cpu, value, count| {
            cpu.set_reg(Reg::Rax, value);
            cpu.set_reg(Reg::Rcx, count);
        });
    }
}

pub(super) fn registers(cpu: &mut sake_arm64::Cpu, value: u64, count: u64) {
    for (index, word) in [(1, value), (3, count)] {
        cpu.set(Gpr::X(Index::new(index).unwrap()), Size::X, word);
    }
}

#[test]
fn arm64_word_rotates_match_the_reference() {
    // rorv x2,x1,x3; extr x2,x1,x1,#13; extr x2,x1,x3,#13;
    // rorv w2,w1,w3.
    for (word, expected) in [(0x9AC3_2C22, 1), (0x93C1_3422, 1), (0x93C3_3422, 0), (0x1AC3_2C22, 0)] {
        let mut case = crate::wide_arm64::program(&[word, 0x1400_0001], 0);
        check::<Arm64>(&mut case, expected, 2, registers);
    }
    // rorv x2,x1,x3; lsrv x4,x1,x3: 右シフトの結果は二つのレジスタを変える。
    let mut shared = crate::wide_arm64::program(&[0x9AC3_2C22, 0x9AC3_2424, 0x1400_0001], 0);
    check::<Arm64>(&mut shared, 0, 3, registers);
}

#[test]
fn constant_rotation_reduces_the_encoded_expression() {
    let (engine, head) = (Engine::default(), Head::new());
    let mut case = crate::wide_arm64::program(&[0x93C1_3422, 0x1400_0001], 0);
    let raw = lifted::<Arm64>(&case);
    for block in [&raw, &simplify(&raw)] {
        // 13 と 51 のシフトは重なるビットが無い。OR を XOR に置けば同じ値で、二つのシフトを残す対照になる。
        let mut control = block.clone();
        let joins: Vec<_> = control.nodes.iter().enumerate().filter_map(|(at, node)| {
            if let Node::Bin(Bin::Or, a, b) = node { Some((at, *a, *b)) } else { None }
        }).collect();
        assert_eq!(joins.len(), 1);
        let (at, a, b) = joins[0];
        control.nodes[at] = Node::Bin(Bin::Xor, a, b);
        let [bytes, ops, turns] = metrics(&head, block);
        let [old_bytes, old_ops, old_turns] = metrics(&head, &control);
        assert_eq!((turns, old_turns), (1, 0));
        assert!(bytes < old_bytes && ops < old_ops);
        // 回数だけを 12 に変え、和が 64 でない形は回転と認めない。
        let mut mismatch = block.clone();
        let slot = mismatch.nodes.iter_mut().find(|node| matches!(node, Node::Const(13))).unwrap();
        *slot = Node::Const(12);
        assert_eq!(metrics(&head, &mismatch)[2], 0);
        let mut loaded = Loaded::new(&engine, &head, &control, &case, Table::Empty);
        for value in VALUES {
            registers(&mut case.cpu, value, 0);
            assert_eq!(compare("二つのシフト", &mut loaded, &control, &case, 2), (Code::Next, 2));
        }
    }
}
