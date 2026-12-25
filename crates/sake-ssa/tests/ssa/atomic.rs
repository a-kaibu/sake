//! 不可分な命令 (LOCK と、メモリと交換する XCHG): 解読した命令と持ち上げたブロックが不可分さを
//! 持ち、変換がそれを変えず、重複ロードの削減が不可分な命令を跨いで読み出しを使い回さない。

use sake_cpu::exec::BlockLimit;
use proptest::prelude::*;
use sake_cpu::Reg;
use sake_cpu::decode::decode;
use sake_cpu::inst::{Atomicity, Op, Place};
use sake_ssa::dedupe::dedupe_loads;
use sake_ssa::ir::Effect;
use sake_ssa::lift::lift;
use sake_ssa::simplify::simplify;
use sake_ssa::smt::{Shape, equivalence};

use super::harness::{CODE, DATA, Ram, compare};

/// LOCK (0xF0) と同時に付けられる接頭辞。
fn prefixed(bytes: &[u8]) -> bool {
    matches!(bytes.first(), Some(0xF0 | 0x66 | 0x67 | 0xF2 | 0xF3 | 0x26 | 0x2E | 0x36 | 0x3E | 0x64 | 0x65))
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 20_000, ..ProptestConfig::default() })]

    /// 接頭辞の無い命令は、メモリと交換する XCHG だけが不可分。LOCK を付けた命令は、解読できれば
    /// 必ず不可分で、長さが 1 増え、命令そのものは同じ。
    #[test]
    fn lock_makes_an_instruction_atomic(bytes in proptest::array::uniform14(any::<u8>())) {
        prop_assume!(!prefixed(&bytes));
        let Ok(plain) = decode(&bytes, 0x1000) else { return Ok(()) };
        let exchange = matches!(plain.op, Op::Xchg { a: Place::Mem(_), .. });
        prop_assert_eq!(plain.atomicity, if exchange { Atomicity::Locked } else { Atomicity::Plain });
        let mut locked = vec![0xF0];
        locked.extend_from_slice(&bytes);
        if let Ok(inst) = decode(&locked, 0x1000) {
            prop_assert_eq!(inst.atomicity, Atomicity::Locked);
            prop_assert_eq!(inst.op, plain.op);
            prop_assert_eq!(inst.len, plain.len.wrapping_add(1));
        }
    }
}

/// `mov eax, [ebx]`・`lock add [ebx + 8], ecx`・`mov edx, [ebx]`・`xchg [ebx + 16], esi`・`ret`。
fn program() -> Ram {
    let mut ram = Ram::new(false);
    let code = [0x8B, 0x03, 0xF0, 0x01, 0x4B, 0x08, 0x8B, 0x13, 0x87, 0x73, 0x10, 0xC3];
    ram.bytes[..code.len()].copy_from_slice(&code);
    ram
}

#[test]
fn lifted_steps_keep_the_atomicity_and_transforms_do_not_change_it() {
    let mut ram = program();
    let block = lift(&mut ram, CODE, None, BlockLimit::MAX);
    let kinds: Vec<Atomicity> = block.steps.iter().map(|step| step.atomicity).collect();
    assert_eq!(kinds, [Atomicity::Plain, Atomicity::Locked, Atomicity::Plain, Atomicity::Locked, Atomicity::Plain]);
    for changed in [simplify(&block), dedupe_loads(&block), simplify(&dedupe_loads(&simplify(&block)))] {
        let after: Vec<Atomicity> = changed.steps.iter().map(|step| step.atomicity).collect();
        assert_eq!(after, kinds);
    }
    // 不可分さだけが違うブロックは同値と見ない。
    let mut other = block.clone();
    other.steps[1].atomicity = Atomicity::Plain;
    assert_eq!(equivalence(&block, &other), Err(Shape::Steps));
}

/// LOCK の後の `mov edx, [ebx]` は、前の `mov eax, [ebx]` の値を使い回さない (他の CPU が書いて
/// いてよい)。LOCK の付いた加算の読み出しも除かない。
#[test]
fn deduplication_does_not_reuse_a_load_across_a_locked_instruction() {
    let mut ram = program();
    let block = simplify(&lift(&mut ram, CODE, None, BlockLimit::MAX));
    let deduped = dedupe_loads(&block);
    let loads = |block: &sake_ssa::ir::Block| block.effects.iter().filter(|effect| matches!(effect, Effect::Load { .. })).count();
    assert_eq!(loads(&deduped), loads(&block), "{:?}", deduped.effects);
    // LOCK を外しても、間の加算の書き込みを越えては除かない (別名の頁なら同じ実体を書きうる)。
    let mut plain = block.clone();
    for step in &mut plain.steps {
        step.atomicity = Atomicity::Plain;
    }
    assert_eq!(loads(&dedupe_loads(&plain)), loads(&plain));
    // どちらも参照実行器と同じに動く。
    let mut cpu = sake_cpu::Cpu::new(CODE);
    cpu.set_reg(Reg::Ebx, DATA);
    cpu.set_reg(Reg::Esp, DATA.wrapping_add(0x800));
    let case = super::harness::Case { ram: program(), cpu };
    compare(&block, &case).unwrap();
    compare(&deduped, &case).unwrap();
}

/// LOCK の付いた加算の読み出しは、同じ番地の前の読み出し (`mov eax, [ebx + 8]`) の値を使い回さない
/// (間に書き込みが無くても、他の CPU が書いていてよい)。
#[test]
fn a_locked_read_does_not_reuse_an_earlier_load_of_the_same_address() {
    let mut ram = Ram::new(false);
    let code = [0x8B, 0x43, 0x08, 0xF0, 0x01, 0x4B, 0x08, 0xC3];
    ram.bytes[..code.len()].copy_from_slice(&code);
    let block = simplify(&lift(&mut ram, CODE, None, BlockLimit::MAX));
    let loads = |block: &sake_ssa::ir::Block| block.effects.iter().filter(|effect| matches!(effect, Effect::Load { .. })).count();
    // 二つの読み出しと、ret の戻り先の読み出し。
    assert_eq!(loads(&block), 3, "{:?}", block.effects);
    assert_eq!(loads(&dedupe_loads(&block)), 3);
    // LOCK が無ければ、同じ番地の二つ目の読み出しは前の値で置き換えてよい。
    let mut plain = block.clone();
    for step in &mut plain.steps {
        step.atomicity = Atomicity::Plain;
    }
    assert_eq!(loads(&dedupe_loads(&plain)), 2);
}

#[test]
fn lock_ranges_keep_their_exact_effect_boundaries() {
    use sake_ssa::dedupe::dedupe_loads_changed;
    // Five reads of [ebx], with two empty steps and a final short jump.
    let code = [0x8B, 0x03, 0x90, 0x8B, 0x0B, 0x8B, 0x13, 0x90, 0x8B, 0x33, 0x8B, 0x3B, 0xEB, 0x00];
    let mut ram = Ram::new(false);
    ram.bytes[..code.len()].copy_from_slice(&code);
    let mut block = simplify(&lift(&mut ram, CODE, None, BlockLimit::MAX));
    assert_eq!(block.effects.len(), 5);
    assert_eq!(block.steps.len(), 8);
    for at in [1, 3, 4] {
        block.steps[at].atomicity = Atomicity::Locked;
    }
    assert!(block.well_formed());
    let changed = dedupe_loads_changed(&block).unwrap();
    assert!(changed.well_formed());
    // 作用の無い不可分な命令 (壁) も、前の読み出しを忘れさせる。
    assert_eq!(changed.effects.len(), 4);
    let ranges: Vec<_> = changed.steps.iter().map(|s| s.first..s.end).collect();
    assert_eq!(ranges, [0..1, 1..1, 1..2, 2..3, 3..3, 3..4, 4..4, 4..4]);
    assert_eq!(block.steps.iter().map(|s| s.atomicity).collect::<Vec<_>>(),
               changed.steps.iter().map(|s| s.atomicity).collect::<Vec<_>>());

    block.steps[1].first = 0;
    assert!(!block.well_formed());
    assert!(dedupe_loads_changed(&block).is_none());
}
