//! SIMD の演算で一語のバイト順を変え、CPU のベクトル状態を変えないことを照合する。

use sake_arm64::{Gpr, Index, Size};
use sake_cpu::inst::sse::Lane;
use sake_ssa::arm64::Arm64;
use sake_ssa::ir::{Bin, Node, NodeOf, Value};
use sake_ssa::ir::vector::{Half, Packed};
use sake_ssa::isa::Statepoint;
use sake_ssa::x64::X64;
use sake_x64::Reg;
use wasmparser::{Operator, Parser, Payload};

use super::*;

/// module のバイト数、全命令数と三つの SIMD 命令の数。
pub(super) fn operator_counts(wasm: &[u8]) -> (usize, usize, [usize; 3]) {
    wasmparser::Validator::new().validate_all(wasm).unwrap();
    let mut total = 0usize;
    let mut packed = [0usize; 3];
    let operators = Parser::new(0).parse_all(wasm).filter_map(|payload| {
        let Payload::CodeSectionEntry(body) = payload.unwrap() else { return None };
        Some(body.get_operators_reader().unwrap())
    }).flatten();
    for op in operators {
        total = total.strict_add(1);
        let op = op.unwrap();
        if matches!(&op, Operator::I64x2Splat) {
            packed[0] = packed[0].strict_add(1);
        } else if matches!(&op, Operator::I8x16Shuffle { .. }) {
            packed[1] = packed[1].strict_add(1);
        } else if matches!(&op, Operator::I64x2ExtractLane { .. }) {
            packed[2] = packed[2].strict_add(1);
        }
    }
    (wasm.len(), total, packed)
}

fn shape<I: Arch<Word = u64>>(head: &Head, block: &Block<I>) -> (usize, usize, [usize; 3]) {
    operator_counts(&module::<I>(head, core::slice::from_ref(block)).unwrap())
}

fn intern<I: Arch<Word = u64>>(block: &mut Block<I>, node: NodeOf<I>) -> Value {
    if let Some(at) = block.nodes.iter().position(|old| *old == node) {
        return Value::at(at).unwrap();
    }
    let value = Value::at(block.nodes.len()).unwrap();
    block.nodes.push(node);
    value
}

fn binary<I: Arch<Word = u64>>(block: &mut Block<I>, op: Bin, a: Value, b: Value) -> Value {
    let (a, b) = if matches!(op, Bin::And | Bin::Or) && b < a { (b, a) } else { (a, b) };
    intern(block, Node::Bin(op, a, b))
}

fn bin<I: Arch<Word = u64>>(block: &mut Block<I>, op: Bin, a: Value, k: u64) -> Value {
    let b = intern(block, Node::Const(k));
    binary(block, op, a, b)
}

/// 持ち上げたブロックの写しで、従来の一語の交換を組み直し、外から見える結果の根を置き換える。
/// 同じ節は共有し、可換な演算は値の番号順にする。参照実行器との照合はそれぞれ行う。
fn scalar_control<I: Arch<Word = u64, Lanes = Packed>>(raw: &Block<I>, full: bool, narrow: bool, masked_last: bool) -> Block<I> {
    let source = raw.nodes.iter().find_map(|node| {
        let Node::Packed(Packed::Splat(Lane::Q, source)) = *node else { return None };
        Some(source)
    }).unwrap();
    let half = raw.nodes.iter().enumerate().find_map(|(at, node)| {
        let Node::Packed(Packed::Half(_, Half::Low)) = *node else { return None };
        Value::at(at)
    }).unwrap();
    let root = if narrow {
        raw.nodes.iter().enumerate().find_map(|(at, node)| {
            let Node::Bin(Bin::And, a, b) = *node else { return None };
            let other = if a == half { b } else if b == half { a } else { return None };
            if raw.constant(other) == Some(u64::from(u32::MAX)) { Value::at(at) } else { None }
        }).unwrap()
    } else {
        half
    };
    let mut scalar = raw.clone();
    let mut x = source;
    for (by, low) in [(8, 0x00FF_00FF_00FF_00FF), (16, 0x0000_FFFF_0000_FFFF), (32, 0xFFFF_FFFF)] {
        if !full && by == 32 {
            break;
        }
        let down = bin(&mut scalar, Bin::Shr, x, by);
        let (down, up) = if by == 32 && !masked_last {
            (down, x)
        } else {
            (bin(&mut scalar, Bin::And, down, low), bin(&mut scalar, Bin::And, x, low))
        };
        let up = bin(&mut scalar, Bin::Shl, up, by);
        x = binary(&mut scalar, Bin::Or, down, up);
    }
    if narrow {
        x = bin(&mut scalar, Bin::And, x, u64::from(u32::MAX));
    }
    for step in &mut scalar.steps {
        step.after = step.after.map(|value| if value == root { x } else { value });
    }
    assert!(scalar.well_formed());
    scalar
}

fn check<I: Arch<Word = u64, Lanes = Packed, Cpu: Guest>>(case: &mut Case<I::Cpu>, full: bool, narrow: bool, masked_last: bool, set: impl Fn(&mut I::Cpu, u64)) {
    let (head, engine) = (Head::new(), Engine::default());
    let raw = lifted::<I>(case);
    assert_eq!(raw.steps.len(), 2);
    let scalar = scalar_control(&raw, full, narrow, masked_last);
    for (candidate, control) in [(&raw, &scalar), (&simplify(&raw), &simplify(&scalar))] {
        let (bytes, operators, packed) = shape(&head, candidate);
        let (old_bytes, old_operators, old_packed) = shape(&head, control);
        assert_eq!(packed, [1, 1, 1]);
        assert_eq!(old_packed, [0, 0, 0]);
        assert!(bytes < old_bytes && operators < old_operators, "{bytes}/{old_bytes} bytes, {operators}/{old_operators} operators");
        let mut new = Loaded::new(&engine, &head, candidate, case, Table::Empty);
        let mut old = Loaded::new(&engine, &head, control, case, Table::Empty);
        for value in [0, u64::MAX, 0x0123_4567_89AB_CDEF, 0x80FF_0201_8877_6655].into_iter().chain((0..64).map(|bit| 1u64.wrapping_shl(bit))) {
            set(&mut case.cpu, value);
            for (budget, want) in [(1, (Code::Short, 0)), (2, (Code::Next, 2))] {
                assert_eq!(compare("バイトの逆順", &mut new, candidate, case, budget), want);
                assert_eq!(compare("従来のバイトの逆順", &mut old, control, case, budget), want);
            }
        }
    }
}

#[test]
fn x64_bswap_uses_a_byte_shuffle_and_matches_the_reference() {
    use super::super::wide::program;
    for (code, full) in [(&[0x0F, 0xC8, 0xEB, 0][..], false), (&[0x48, 0x0F, 0xC8, 0xEB, 0], true)] {
        let mut case = program(code, 0);
        check::<X64>(&mut case, full, !full, false, |cpu, value| cpu.set_reg(Reg::Rax, value));
    }
}

#[test]
fn arm64_rev_uses_a_byte_shuffle_and_matches_the_reference() {
    use super::super::wide_arm64::program;
    let input = Gpr::X(Index::new(1).unwrap());
    for (word, full, narrow) in [
        (0x5AC0_0822, false, true), // rev w2,w1
        (0xDAC0_0822, false, false), // rev32 x2,x1
        (0xDAC0_0C22, true, false), // rev x2,x1
    ] {
        let mut case = program(&[word, 0x1400_0001], 0);
        check::<Arm64>(&mut case, full, narrow, true, |cpu, value| cpu.set(input, Size::X, value));
    }
}

#[test]
fn arm64_rev16_and_rbit_keep_scalar_operators() {
    use super::super::wide_arm64::program;
    let (head, engine) = (Head::new(), Engine::default());
    let input = Gpr::X(Index::new(1).unwrap());
    for word in [0x5AC0_0422, 0xDAC0_0422, 0x5AC0_0022, 0xDAC0_0022] {
        let mut case = program(&[word, 0x1400_0001], 0);
        let raw = lifted::<Arm64>(&case);
        assert_eq!(raw.steps.len(), 2);
        for block in [&raw, &simplify(&raw)] {
            assert_eq!(shape(&head, block).2, [0, 0, 0]);
            let mut loaded = Loaded::new(&engine, &head, block, &case, Table::Empty);
            for value in [0, 1, u64::MAX, 0x0123_4567_89AB_CDEF] {
                case.cpu.set(input, Size::X, value);
                assert_eq!(compare("従来の演算", &mut loaded, block, &case, 2), (Code::Next, 2));
            }
        }
    }
}
