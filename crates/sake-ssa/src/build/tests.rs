//! 持ち上げの固定長の共有表が値を取り違えず、作用や命令の取り消しを変えない。

use sake_cpu::Width;

use crate::ir::{Bin, Effect, EffectId, Node, Un, Value, Wide};
use crate::ir::vector::Packed;
use crate::isa::{Isa, X86};
use sake_cpu::inst::sse::Lane;
use crate::simplify::seen::Seen;

use super::{Builder, SEEN_CAP, SEEN_SLOTS};

/// 純粋な式は最初の番号を返し、交換可能な演算だけは引数を入れ替えても同じ式にする。
#[test]
fn pure_builder_nodes_reuse_the_first_value() {
    let mut b = Builder::<X86>::default();
    let a = b.c(17);
    let c = b.c(29);
    assert_eq!(b.c(17), a);
    for op in Bin::ALL {
        let forward = b.bin(op, a, c);
        assert_eq!(b.bin(op, a, c), forward);
        let reverse = b.bin(op, c, a);
        let commutes = matches!(op, Bin::Add | Bin::And | Bin::Or | Bin::Xor | Bin::Eq | Bin::Mul | Bin::MulHigh | Bin::MulHighU);
        assert_eq!(op.commutes(), commutes);
        assert_eq!(forward == reverse, commutes);
        assert_eq!(b.nodes.get(forward.index()), Some(&Node::Bin(op, a, c)));
        if !commutes {
            assert_eq!(b.nodes.get(reverse.index()), Some(&Node::Bin(op, c, a)));
        }
    }
    // この三つも読み出しや作用ではない。
    let nodes = [Node::Un(Un::Clz, a), Node::Select(a, a, c), Node::Wide(Wide::DivU, a, c, a)];
    for node in nodes {
        let at = b.intern(node);
        let count = b.nodes.len();
        assert_eq!(b.intern(node), at);
        assert_eq!(b.nodes.len(), count);
        assert_eq!(b.nodes.get(at.index()), Some(&node));
    }
    assert!(b.effects.is_empty());
}

/// 同じ 128 ビットの式も両方の 64 ビット ISA で共有し、別の引数を取り違えない。
#[test]
fn packed_builder_nodes_keep_distinct_operands() {
    fn check<M: Isa<Word = u64, Lanes = Packed>>() {
        let mut b = Builder::<M>::default();
        let a = b.c(17);
        let c = b.c(29);
        let first = Node::Packed(Packed::Splat(Lane::Q, a));
        let second = Node::Packed(Packed::Splat(Lane::Q, c));
        let one = b.intern(first);
        let two = b.intern(second);
        assert_ne!(one, two);
        assert_eq!(b.intern(first), one);
        assert_eq!(b.intern(second), two);
        assert_eq!(b.nodes.len(), 4);
        assert_eq!(b.nodes.get(one.index()), Some(&first));
        assert_eq!(b.nodes.get(two.index()), Some(&second));
    }
    check::<crate::x64::X64>();
    check::<crate::arm64::Arm64>();
}

/// ハッシュの欄が同じでも違う節なら別の番号を持つ (欄の数より一つ多い定数で必ず衝突する)。
#[test]
fn builder_intern_distinguishes_colliding_nodes() {
    let mut slots = [None; SEEN_SLOTS];
    let mut collision = None;
    for k in 0..=u32::try_from(SEEN_SLOTS).unwrap() {
        let node: Node = Node::Const(k);
        let start = Seen::start(node, SEEN_SLOTS - 1);
        let slot = slots.get_mut(start).unwrap();
        if let Some(prior) = *slot {
            collision = Some((prior, k));
            break;
        }
        *slot = Some(k);
    }
    let (a, c) = collision.unwrap();
    assert_ne!(a, c);
    let mut b = Builder::<X86>::default();
    let one = b.c(a);
    let two = b.c(c);
    assert_ne!(one, two);
    assert_eq!(b.c(a), one);
    assert_eq!(b.c(c), two);
    assert_eq!(b.nodes, [Node::Const(a), Node::Const(c)]);
    assert_eq!(b.seen_len, 2);
}

/// 3/4 まで覚えた後は新しい節を共有しないが、既に覚えた節は見失わず、表は成長しない。
#[test]
fn builder_intern_retains_hits_and_stops_inserting_at_capacity() {
    let mut b = Builder::<X86>::default();
    let limit = u32::try_from(SEEN_CAP).unwrap();
    for k in 0..limit {
        assert_eq!(b.c(k), Value(k));
    }
    assert_eq!(b.seen_len, SEEN_CAP);
    let first = b.c(limit);
    let second = b.c(limit);
    assert_eq!(first, Value(limit));
    assert_eq!(second, Value(limit.strict_add(1)));
    let count = b.nodes.len();
    for k in 0..limit {
        assert_eq!(b.c(k), Value(k));
    }
    assert_eq!(b.nodes.len(), count);
    assert_eq!(b.seen_len, SEEN_CAP);
    assert_eq!(b.seen.iter().filter(|&&slot| slot != 0).count(), SEEN_CAP);
    assert_eq!(b.nodes.get(first.index()), Some(&Node::Const(limit)));
    assert_eq!(b.nodes.get(second.index()), Some(&Node::Const(limit)));
}

/// 同じ番地の読み出しでも、それぞれの作用とその番号は持ち上げで変えない。
#[test]
fn builder_keeps_each_load_and_its_effect() {
    let mut b = Builder::<X86>::default();
    let addr = b.c(0x1000);
    let read = [b.load(Width::W32, addr), b.load(Width::W32, addr)];
    assert_ne!(read[0], read[1]);
    for (at, value) in read.into_iter().enumerate() {
        assert_eq!(b.nodes.get(value.index()), Some(&Node::Load(EffectId::at(at).unwrap())));
        assert_eq!(b.effects.get(at), Some(&Effect::Load { width: Width::W32, addr }));
    }
    assert_eq!(b.effects.len(), 2);
    assert_eq!(b.seen_len, 1);
}

/// 命令を拒む場合と番号が収まらない場合の両方で、取り消した番号を共有表に残さない。
#[test]
fn builder_rollback_forgets_discarded_slots() {
    for full in [false, true] {
        let mut b = Builder::<X86>::default();
        let kept = b.c(11);
        let mark = b.mark();
        let dropped = b.c(22);
        b.load(Width::W32, kept);
        b.full = full;
        let next = full.then_some(dropped);
        assert_eq!(b.close(mark, next, None), None);
        assert_eq!(b.nodes, [Node::Const(11)]);
        assert!(b.effects.is_empty());
        assert!(!b.full);
        assert_eq!(b.seen_len, 0);
        assert!(b.seen.iter().all(|&slot| slot == 0));

        let reused = b.c(33);
        assert_eq!(reused, dropped);
        let again = b.c(22);
        assert_ne!(again, reused);
        assert_eq!(b.nodes.get(reused.index()), Some(&Node::Const(33)));
        assert_eq!(b.nodes.get(again.index()), Some(&Node::Const(22)));
        assert_eq!(b.c(22), again);
    }
}
