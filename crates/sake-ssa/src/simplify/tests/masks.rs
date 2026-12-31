//! 同じ値に掛けた mask をまとめる簡約の検査。

use alloc::vec::Vec;

use crate::ir::{Input, Node, NoVector, Value};

use super::{Seen, Table};

/// 同じ値の定数マスクだけを一つにまとめる。異なる入力の値は共有しない。
#[test]
fn masks_of_one_value_merge_without_merging_distinct_values() {
    use crate::ir::{Bin, Lanes};
    use crate::isa::{Entry, Word};

    fn check<W: Word, I: Entry, V: Lanes>(inputs: [I; 2]) {
        fn read<W: Word, I: Entry, V: Lanes>(table: &Table<W, I, V>, value: Value, bindings: [(I, W); 2]) -> W {
            match table.node(value).unwrap() {
                Node::Input(input) => bindings.into_iter().find(|(name, _)| *name == input).unwrap().1,
                Node::Const(word) => word,
                Node::Bin(Bin::And, a, b) => read(table, a, bindings) & read(table, b, bindings),
                Node::Bin(Bin::Or, a, b) => read(table, a, bindings) | read(table, b, bindings),
                node @ (Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..) | Node::Packed(_)) => panic!("unexpected node {node:?}"),
            }
        }
        let zero = W::from(0);
        let alternating = W::truncate(0xaaaa_aaaa_aaaa_aaaau128);
        let top = W::MAX & !W::MAX.wrapping_shr(1);
        let cases = [
            (zero, zero), (zero, top), (W::MAX, top), (top, top),
            (top | W::from(3), top | W::from(5)),
            (top, W::from(1)), (alternating, !alternating),
        ];
        for (j, k) in cases {
            for j_first in [false, true] {
                for k_first in [false, true] {
                    for reverse in [false, true] {
                        let mut table: Table<W, I, V> = Table {
                            nodes: Vec::new(), reached: Vec::new(), seen: Seen::with_room(0),
                            zero: None, one: None, full: false,
                        };
                        let [x, y] = inputs.map(|input| table.add(Node::Input(input)));
                        let jv = table.add(Node::Const(j));
                        let kv = table.add(Node::Const(k));
                        let lhs = if j_first { table.bin(Bin::And, jv, x) } else { table.bin(Bin::And, x, jv) };
                        let rhs = if k_first { table.bin(Bin::And, kv, x) } else { table.bin(Bin::And, x, kv) };
                        let got = if reverse { table.bin(Bin::Or, rhs, lhs) } else { table.bin(Bin::Or, lhs, rhs) };
                        let merged = j | k;
                        // A full operand mask can already have become x, so only demand the
                        // two-And shape when neither operand mask was all bits.
                        if j != W::MAX && k != W::MAX {
                            if merged == W::MAX {
                                assert_eq!(got, x);
                            } else if merged == zero {
                                assert_eq!(table.constant(got), Some(zero));
                            } else {
                                let Node::Bin(Bin::And, source, mask) = table.node(got).unwrap() else { panic!("mask did not merge") };
                                assert_eq!(source, x);
                                assert_eq!(table.constant(mask), Some(merged));
                            }
                        }
                        let other = table.bin(Bin::And, y, kv);
                        let distinct = table.bin(Bin::Or, lhs, other);
                        if j != zero && k != zero {
                            assert_eq!(table.node(distinct), Some(Node::Bin(Bin::Or, lhs, other)));
                        }
                        for a in [zero, W::MAX, top, alternating, !alternating, W::from(7)] {
                            for b in [zero, W::MAX, top, alternating, !alternating, W::from(7)] {
                                let bindings = [(inputs[0], a), (inputs[1], b)];
                                assert_eq!(read(&table, got, bindings), (a & j) | (a & k));
                                assert_eq!(read(&table, distinct, bindings), (a & j) | (b & k));
                            }
                        }
                    }
                }
            }
        }
    }

    check::<u32, _, NoVector>([Input::Reg(sake_cpu::Reg::Eax), Input::Reg(sake_cpu::Reg::Ecx)]);
    check::<u64, _, crate::ir::vector::Packed>([
        crate::x64::Input::Reg(sake_x64::Reg::Rax),
        crate::x64::Input::Reg(sake_x64::Reg::Rcx),
    ]);
}

/// 定数でない積でも、引数の立てうるビットの共通部分だけが立つ。
#[test]
fn intersection_of_nonliteral_bounds_removes_redundant_masks() {
    use crate::ir::{Bin, Kind};
    use crate::isa::{Entry, Isa, Word};

    fn check<M: Isa>() {
        let mut table: Table<M::Word, M::Input, M::Lanes> = Table { nodes: Vec::new(), reached: Vec::new(), seen: Seen::with_room(0), zero: None, one: None, full: false };
        let mut inputs = M::Input::all().filter(|input| input.kind() == Kind::Word);
        let x = table.add(Node::Input(inputs.next().unwrap()));
        let y = table.add(Node::Input(inputs.next().unwrap()));
        let mask = table.constant_value(0xff);
        let other_mask = table.constant_value(0xff00);
        let low = table.bin(Bin::And, x, mask);
        let high = table.bin(Bin::And, y, other_mask);
        let joined = table.bin(Bin::And, low, y);
        assert_eq!(table.reach(joined), M::Word::from(0xff));
        assert_eq!(table.bin(Bin::And, joined, mask), joined);
        let disjoint = table.bin(Bin::And, low, high);
        assert_eq!(table.reach(disjoint), M::Word::from(0));
        assert_eq!(table.bin(Bin::And, disjoint, mask), disjoint);
        let masked = table.bin(Bin::And, joined, other_mask);
        assert_eq!(table.constant(masked), Some(M::Word::from(0)));
        let unknown = table.bin(Bin::And, x, y);
        assert_eq!(table.reach(unknown), M::Word::MAX);
        assert_ne!(table.bin(Bin::And, unknown, mask), unknown);
    }
    check::<crate::isa::X86>();
    check::<crate::x64::X64>();
    check::<crate::arm64::Arm64>();
}
