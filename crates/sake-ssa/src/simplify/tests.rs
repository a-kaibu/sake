//! 共有表の衝突と、成長で欄の位置が変わる境界の検査。

use alloc::vec::Vec;

use crate::ir::{Input, Node, NoVector, Value};

use super::{Seen, Table};

fn empty_table(room: usize) -> Table<u32, Input, NoVector> {
    Table { nodes: Vec::new(), reached: Vec::new(), seen: Seen::with_room(room), zero: None, one: None, full: false }
}

fn table_with_input() -> (Table<u32, Input, NoVector>, Value) {
    let mut table = empty_table(0);
    let input = table.add(Node::Input(Input::Reg(sake_cpu::Reg::Eax)));
    (table, input)
}

/// 同じ欄から始まる値が表の末尾を跨いで衝突し、表が二度成長しても、既存の値を見失わない。
#[test]
fn collisions_keep_their_values_when_the_table_grows() {
    let nodes: Vec<Node> = (0..65_536u32).map(Node::Const).filter(|node| Seen::start(*node, 63) == 63).take(96).collect();
    assert_eq!(nodes.len(), 96);
    let mut table = empty_table(0);
    // 一巡目に全て挿入し、二巡目は同じ値を引く。どちらも値の番号は初めの挿入順に一致する。
    for _ in 0..2 {
        for (at, node) in nodes.iter().copied().enumerate() {
            assert_eq!(table.add(node), Value::at(at).unwrap());
        }
        assert!(table.seen.slots.len() >= 256);
        assert_eq!(table.nodes.len(), nodes.len());
    }
}

/// The frequently used constants keep their first number even while the
/// general table grows, without occupying its hash slots.
#[test]
fn small_constants_keep_their_numbers_across_growth() {
    let mut table = empty_table(0);
    let zero = table.add(Node::Const(0));
    let one = table.add(Node::Const(1));
    for k in 2..=256 {
        table.add(Node::Const(k));
    }
    assert_eq!(table.add(Node::Const(0)), zero);
    assert_eq!(table.add(Node::Const(1)), one);
    assert_eq!(table.reach(zero), 0);
    assert_eq!(table.reach(one), 1);
    assert_eq!(table.nodes.len(), 257);
    assert_eq!(table.seen.len, 255);
}

proptest::proptest! {
    /// 無作為な値の列 (重複を含む) を、無作為な初めの大きさの表に足す。同じ値は初めに足した番号を
    /// 返し、違う値は新しい番号になる。空き欄を使い回す挿入が、成長を跨いでも値を取り違えない。
    #[test]
    fn the_table_returns_the_first_number_of_each_value(values in proptest::collection::vec(0u32..64, 0..300), room in 0usize..8) {
        let mut table = empty_table(room);
        let mut first: Vec<(u32, Value)> = Vec::new();
        for value in values {
            let got = table.add(Node::Const(value));
            if let Some((_, number)) = first.iter().find(|(seen, _)| *seen == value) { proptest::prop_assert_eq!(got, *number) } else {
                proptest::prop_assert_eq!(got, Value::at(first.len()).unwrap());
                first.push((value, got));
            }
        }
        proptest::prop_assert_eq!(table.nodes.len(), first.len());
    }
}

/// 節を足したときの事実を従来の再帰的な走査と比べる。未知の事実と繰り返す参照も成長を跨いで保つ。
#[test]
fn cached_reach_matches_recursive_walk() {
    use crate::ir::{Bin, Un, Wide};
    fn reference(table: &Table<u32, Input, NoVector>, a: Value) -> Option<u32> {
        match table.node(a)? {
            Node::Const(k) => Some(k),
            Node::Bin(Bin::And, x, y) => Some(reference(table, x).unwrap_or(u32::MAX) & reference(table, y).unwrap_or(u32::MAX)),
            Node::Bin(Bin::Eq | Bin::Ult | Bin::Slt, _, _) | Node::Wide(Wide::OverU | Wide::OverS, ..) => Some(1),
            Node::Un(..) => Some(63),
            Node::Bin(Bin::Or | Bin::Xor, x, y) | Node::Select(_, x, y) => Some(reference(table, x)? | reference(table, y)?),
            Node::Bin(Bin::Shl, x, by) => Some(reference(table, x).unwrap_or(u32::MAX).wrapping_shl(table.constant(by)?)),
            Node::Bin(Bin::Shr, x, by) => Some(reference(table, x).unwrap_or(u32::MAX).wrapping_shr(table.constant(by)?)),
            Node::Input(_) | Node::Load(_) | Node::Bin(Bin::Add | Bin::Sub | Bin::Sar | Bin::Mul | Bin::MulHigh | Bin::MulHighU, _, _) | Node::Wide(Wide::DivU | Wide::RemU | Wide::DivS | Wide::RemS, ..) | Node::Packed(_) => None,
        }
    }
    let (mut table, input) = table_with_input();
    let mut values = alloc::vec![input, table.add(Node::Const(0xff)), table.add(Node::Const(8)), table.add(Node::Const(0))];
    for i in 0..160usize {
        let a = values[i % values.len()];
        let b = values[i.wrapping_mul(7).wrapping_add(1) % values.len()];
        let node = match i % 9 {
            0 => Node::Const(u32::try_from(i).unwrap()),
            1 => Node::Bin(Bin::And, a, b),
            2 => Node::Bin(Bin::Or, a, b),
            3 => Node::Bin(Bin::Xor, a, b),
            4 => Node::Bin(Bin::Shl, a, b),
            5 => Node::Bin(Bin::Shr, a, b),
            6 => Node::Select(input, a, b),
            7 => Node::Un(Un::Clz, a),
            _ => Node::Bin(Bin::Eq, a, b),
        };
        let value = table.add(node);
        values.push(value);
        assert_eq!(table.reach(value), reference(&table, value).unwrap_or(u32::MAX));
    }
    for value in values {
        assert_eq!(table.reach(value), reference(&table, value).unwrap_or(u32::MAX));
    }
    assert_eq!(table.reached.len(), table.nodes.len());
}

/// 同じ部分式を繰り返す深い共有グラフでも、先に求めた事実を使う。
#[test]
fn shared_reach_stays_bounded() {
    use crate::ir::Bin;
    let (mut table, input) = table_with_input();
    let mask = table.add(Node::Const(0xff));
    let mut value = table.add(Node::Bin(Bin::And, input, mask));
    for _ in 0..128 {
        let left = table.add(Node::Bin(Bin::Or, value, value));
        value = table.add(Node::Bin(Bin::Xor, left, value));
    }
    assert_eq!(table.reach(value), 0xff);
}

/// 番号を付けながら控えた根は、番号を付けた後に別の順路で読んだ全ての根と一致する。
#[test]
fn roots_marked_during_remap_match_the_independent_root_walk() {
    use crate::ir::{Block, Stop};
    use crate::isa::Isa;
    use crate::simplify::{fold, mapped_root, rebuild, remap_refs, simplify, simplify_owned};
    use super::sweep::mapped;
    use sake_cpu::exec::BlockLimit;
    use sake_harness::wide::{CODE, case};
    use sake_harness::Rng;
    use crate::Rounding;

    fn check<M: Isa>(raw: Block<M>) {
        if !raw.well_formed() {
            assert_eq!(simplify(&raw), raw);
            assert_eq!(simplify_owned(raw.clone()), raw);
            return;
        }
        let folded_once = fold(&raw).unwrap();
        let map = folded_once.map;
        let nodes = folded_once.table.nodes;
        let mut live = alloc::vec![false; nodes.len()];
        let folded = rebuild(&raw, nodes, |value| mapped_root(&map, &mut live, value));
        let mut expected = alloc::vec![false; folded.nodes.len()];
        for root in folded.roots() {
            expected[root.index()] = true;
        }
        assert_eq!(live, expected);
        let mut owned = raw.clone();
        owned.nodes.clone_from(&folded.nodes);
        live.fill(false);
        remap_refs(&mut owned, |value| mapped_root(&map, &mut live, value));
        assert_eq!(owned, folded);
        assert_eq!(live, expected);
        let mut visited = Vec::new();
        let mut original = raw.clone();
        remap_refs(&mut original, |value| {
            visited.push(value);
            mapped(&map, value)
        });
        assert!(visited.into_iter().eq(raw.roots()));
        assert_eq!(simplify(&raw), simplify_owned(raw));
    }

    for bytes in [
        &[0x8b, 0x01, 0x83, 0xc0, 1, 0x89, 0x02, 0xc3][..],
        &[0x66, 0x0f, 0x6f, 0x01, 0x66, 0x0f, 0x7f, 0x02, 0xc3],
        &[0xd9, 0x00, 0xd8, 0x01, 0xd9, 0x1a, 0xc3],
        &[0x0f, 0x6f, 0x01, 0x0f, 0x7f, 0x02, 0xc3],
    ] {
        let raw = crate::lift::lift_bytes(0x1000, bytes, None, BlockLimit::MAX);
        assert!(!raw.steps.is_empty());
        check(raw);
    }
    for seed in 0..256u64 {
        let mut rng = Rng::new(seed);
        let bytes: Vec<u8> = (0..64).map(|_| rng.byte()).collect();
        check(crate::lift::lift_bytes(0x1000, &bytes, None, BlockLimit::MAX));
        let x64_lift = |ram: &mut sake_harness::Flat, pc, limit| crate::x64::lift::lift(ram, pc, None, limit, Rounding::Rounded);
        let mut x64 = case::<sake_x64::Cpu>(seed, 8, |ram, pc| {
            let block = x64_lift(ram, pc, BlockLimit::ONE);
            (block.steps.len() == 1).then_some(block.stop == Stop::Branch)
        });
        check(x64_lift(&mut x64.ram, CODE, BlockLimit::MAX));
        let arm_lift = |ram: &mut sake_harness::Flat, pc, limit| crate::arm64::lift::lift(ram, pc, None, limit, Rounding::Rounded);
        let mut arm = case::<sake_arm64::Cpu>(seed, 8, |ram, pc| {
            let block = arm_lift(ram, pc, BlockLimit::ONE);
            (block.steps.len() == 1).then_some(block.stop == Stop::Branch)
        });
        check(arm_lift(&mut arm.ram, CODE, BlockLimit::MAX));
    }
    let mut broken = crate::lift::lift_bytes(0x1000, &[0x90, 0xc3], None, BlockLimit::MAX);
    broken.steps[0].after.eip = Value(u32::MAX);
    assert!(!broken.well_formed());
    check(broken);
}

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
