//! 重複ロードの削減: 前の読み出しと同じ番地・同じ幅の読み出しで、その間に重なりうる書き込みが
//! 無ければ、前の読み出しの値を使い、読み出しの作用を除く。
//!
//! 同じ番地・同じ幅の読み出しは、メモリの内容が変わらない限り同じ値を返し、前の読み出しが成功
//! していれば失敗しない (アクセスの成否は番地・幅・種類だけで決まる)。書き込みとの重なりは、同じ
//! 基底の値に定数を足した番地どうしだけを重ならないと見て、それ以外は重なりうると見る。作用の数が
//! 変わるので、変換の前後は試験がメモリの模型つきの問い ([`crate::smt::outcome`]) で確かめる。
//!
//! 不可分な命令 (LOCK) は他の CPU との順序を決めるバリアなので、その読み出しは除かず、その前の
//! 読み出しの値をその後で使い回さない。

use alloc::vec::Vec;

use sake_cpu::inst::Atomicity;

use crate::ir::{Bin, Block, Effect, Node, Step, Value};

/// 番地を (基底, 定数) に分ける。基底が無ければ定数の番地。
fn split(block: &Block, addr: Value) -> (Option<Value>, u32) {
    match block.node(addr) {
        Some(Node::Const(k)) => (None, k),
        Some(Node::Bin(Bin::Add, base, offset)) => match block.node(offset) {
            Some(Node::Const(k)) => (Some(base), k),
            Some(Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Select(..)) | None => (Some(addr), 0),
        },
        Some(Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Select(..)) | None => (Some(addr), 0),
    }
}

/// `a` から `wa` バイトと `b` から `wb` バイトが重ならないと分かるか。
fn disjoint(block: &Block, a: Value, wa: u32, b: Value, wb: u32) -> bool {
    let ((base_a, at_a), (base_b, at_b)) = (split(block, a), split(block, b));
    base_a == base_b && at_b.wrapping_sub(at_a) >= wa && at_a.wrapping_sub(at_b) >= wb
}

/// 重複した読み出しを除いたブロック。約束の成り立たないブロックは、そのまま返す。
#[must_use]
pub fn dedupe_loads(block: &Block) -> Block {
    if !block.well_formed() {
        return block.clone();
    }
    // 読み出しの作用 k の値の位置。
    let load_node = |k: usize| block.nodes.iter().position(|node| *node == Node::Load(u32::try_from(k).unwrap_or(u32::MAX)));
    // 作用ごとに、同じ値を返す前の読み出し (除く作用) か、残す作用か。
    let mut same: Vec<Option<usize>> = alloc::vec![None; block.effects.len()];
    let mut known: Vec<(usize, Value, u32)> = Vec::new();
    // 作用 k が不可分な命令の作用か。
    let locked = |k: usize| {
        block.steps.iter().any(|step| {
            step.atomicity == Atomicity::Locked && usize::try_from(step.first).is_ok_and(|first| first <= k) && usize::try_from(step.end).is_ok_and(|end| k < end)
        })
    };
    for (k, effect) in block.effects.iter().enumerate() {
        if locked(k) {
            // バリア: 前の読み出しを忘れ、この命令の読み出しも覚えない。
            known.clear();
            continue;
        }
        match *effect {
            Effect::Load { width, addr } => {
                let found = known.iter().find(|(_, at, w)| *at == addr && *w == width.bytes()).map(|(j, _, _)| *j);
                match found {
                    Some(j) => {
                        if let Some(slot) = same.get_mut(k) {
                            *slot = Some(j);
                        }
                    }
                    None => {
                        if load_node(k).is_some() {
                            known.push((k, addr, width.bytes()));
                        }
                    }
                }
            }
            Effect::Store { width, addr, value: _ } => {
                known.retain(|(_, at, w)| disjoint(block, *at, *w, addr, width.bytes()));
            }
        }
    }
    // 残す作用の新しい番号。
    let mut renumber: Vec<Option<u32>> = Vec::with_capacity(block.effects.len());
    let mut effects = Vec::new();
    for (k, effect) in block.effects.iter().enumerate() {
        if same.get(k).copied().flatten().is_some() {
            renumber.push(None);
        } else {
            renumber.push(u32::try_from(effects.len()).ok());
            effects.push(*effect);
        }
    }
    let steps = block
        .steps
        .iter()
        .map(|step| {
            let kept = |end: u32| -> u32 {
                let end = usize::try_from(end).unwrap_or(usize::MAX);
                let count = renumber.iter().take(end).filter(|slot| slot.is_some()).count();
                u32::try_from(count).unwrap_or(u32::MAX)
            };
            Step { first: kept(step.first), end: kept(step.end), ..*step }
        })
        .collect();
    let nodes = block
        .nodes
        .iter()
        .map(|node| match *node {
            Node::Load(k) => {
                let at = usize::try_from(k).unwrap_or(usize::MAX);
                match same.get(at).copied().flatten() {
                    // 前の読み出しの値と同じ: 0 を足した値にする (値の番号を変えずに置き換える)。
                    Some(j) => match load_node(j) {
                        Some(earlier) => Node::Bin(Bin::Or, Value(u32::try_from(earlier).unwrap_or(u32::MAX)), Value(u32::try_from(earlier).unwrap_or(u32::MAX))),
                        None => *node,
                    },
                    None => Node::Load(renumber.get(at).copied().flatten().unwrap_or(u32::MAX)),
                }
            }
            Node::Const(_) | Node::Input(_) | Node::Bin(..) | Node::Select(..) => *node,
        })
        .collect();
    Block { start: block.start, end: block.end, nodes, effects, steps, stop: block.stop }
}
