//! 最適化の取りこぼし: 簡約した後のブロックに、どの出口からも使われない計算が残らない。
//!
//! 命令ごとのフラグは「前のフラグの残すビット | 新しいフラグの書くビット」で合成する。次の命令がそれを
//! また「残すビット」で選ぶと、書き直されたビットの計算 (前の命令のパリティ・補助桁・あふれ) は、`|` の
//! 中へ配って 0 にしないと終わりの状態に残る。フラグを書かない形 (lea) に置き換えた列と、終わりの状態を
//! 作る計算の大きさを比べる。同じなら、書き直されたフラグの計算は残っていない。

use sake_cpu::exec::BlockLimit;
use sake_ssa::ir::{Block, Node, Value};
use sake_ssa::lift::lift;
use sake_ssa::simplify::simplify;

use crate::harness::{CODE, Ram};

/// `code` の後に hlt を置いて持ち上げ、簡約したブロック。
fn simplified(code: &[u8]) -> Block {
    let mut ram = Ram::new(false);
    ram.bytes[..code.len()].copy_from_slice(code);
    ram.bytes[code.len()] = 0xF4;
    simplify(&lift(&mut ram, CODE, None, BlockLimit::MAX))
}

/// 値 `roots` を作る値の数。
fn cost(block: &Block, roots: &[Value]) -> usize {
    let mut live = vec![false; block.nodes.len()];
    let mut stack: Vec<Value> = roots.to_vec();
    while let Some(value) = stack.pop() {
        let Some(slot) = live.get_mut(value.index()) else { continue };
        if std::mem::replace(slot, true) {
            continue;
        }
        match block.node(value) {
            Some(Node::Bin(_, a, b)) => stack.extend([a, b]),
            Some(Node::Un(_, a)) => stack.push(a),
            Some(Node::Select(c, a, b) | Node::Wide(_, c, a, b)) => stack.extend([c, a, b]),
            Some(Node::Const(_) | Node::Input(_) | Node::Load(_)) | None => {}
        }
    }
    live.into_iter().filter(|live| *live).count()
}

/// 最後の命令の後の状態 (レジスタとフラグ) を作る値の数。
fn final_cost(block: &Block) -> usize {
    let last = block.steps.last().expect("命令を持ち上げた").after;
    let mut roots = last.regs.to_vec();
    roots.push(last.flags);
    cost(block, &roots)
}

/// 最後の命令の後のフラグだけが使う値の数 (レジスタを作る値を除く)。
fn flags_only_cost(block: &Block) -> usize {
    let last = block.steps.last().expect("命令を持ち上げた").after;
    final_cost(block).saturating_sub(cost(block, &last.regs))
}

/// 二つの add の最初のフラグは二つ目が全て書き直す。dec は CF を残すので、二つ目の CF だけが残る。
#[test]
fn flags_that_later_instructions_overwrite_cost_nothing() {
    // add eax, ecx / add eax, edx / dec ecx
    let with_flags = simplified(&[0x01, 0xC8, 0x01, 0xD0, 0x49]);
    // lea eax, [eax + ecx] / add eax, edx / dec ecx (最初の足し算はフラグを書かない)
    let without = simplified(&[0x8D, 0x04, 0x08, 0x01, 0xD0, 0x49]);
    assert_eq!(with_flags.steps.len(), 3);
    assert_eq!(without.steps.len(), 3);
    assert_eq!(final_cost(&with_flags), final_cost(&without));
}

/// 三つ続く論理演算 (and・or・xor) は全てのフラグを書き直すので、最後の一つのフラグの計算だけが残る。
#[test]
fn only_the_last_logic_flags_reach_the_end() {
    // and eax, ecx / or eax, edx / xor eax, ebx
    let all = simplified(&[0x21, 0xC8, 0x09, 0xD0, 0x31, 0xD8]);
    // xor eax, ebx だけ
    let one = simplified(&[0x31, 0xD8]);
    assert_eq!(all.steps.len(), 3);
    assert_eq!(flags_only_cost(&all), flags_only_cost(&one));
}

/// 値 `root` を作る値にある左シフト (フラグを EFLAGS の欄へ置く合成) の数。
fn shifts_in(block: &Block, root: Value) -> usize {
    let mut seen = vec![false; block.nodes.len()];
    let mut stack = vec![root];
    let mut shifts = 0usize;
    while let Some(value) = stack.pop() {
        let Some(slot) = seen.get_mut(value.index()) else { continue };
        if std::mem::replace(slot, true) {
            continue;
        }
        match block.node(value) {
            Some(Node::Bin(op, a, b)) => {
                if op == sake_ssa::ir::Bin::Shl {
                    shifts = shifts.wrapping_add(1);
                }
                stack.extend([a, b]);
            }
            Some(Node::Un(_, a)) => stack.push(a),
            Some(Node::Select(c, a, b) | Node::Wide(_, c, a, b)) => stack.extend([c, a, b]),
            Some(Node::Const(_) | Node::Input(_) | Node::Load(_)) | None => {}
        }
    }
    shifts
}

/// 直前の命令のフラグで分岐する条件は、EFLAGS の欄へ合成して読み戻さず、フラグの値を直接使う。
#[test]
fn a_branch_on_fresh_flags_reads_the_comparison_directly() {
    // dec ecx / jnz 先頭、sub eax, ebx / jb 先頭、cmp eax, ebx / jo 先頭、add eax, ebx / js 先頭
    for code in [&[0x49u8, 0x75, 0xFD][..], &[0x29, 0xD8, 0x72, 0xFC], &[0x39, 0xD8, 0x70, 0xFC], &[0x01, 0xD8, 0x78, 0xFC]] {
        let block = simplified(code);
        let eip = block.steps.last().expect("命令を持ち上げた").after.eip;
        assert_eq!(shifts_in(&block, eip), 0, "{code:02x?}: {:?}", block.nodes);
    }
}
