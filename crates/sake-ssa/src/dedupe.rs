//! 重複ロードの削減: 前の読み出しか書き込みと同じ番地・同じ幅の読み出しで、その間に重なりうる
//! 書き込みが無ければ、読み出しの値を前の値にする。
//!
//! - 前が読み出しなら、読み出しの作用を除く。同じ番地・同じ幅の読み出しは、メモリの内容が変わらない
//!   限り同じ値を返し、前の読み出しが成功していれば失敗しない (アクセスの成否は番地・幅・種類だけで
//!   決まる)。
//! - 前が書き込みなら、読み出しの作用は残し (書けた番地が読めるとは限らない: 書き込みだけできる
//!   ページがある)、値を書いた値の下位の幅にする。読み出しが成功すれば、書いたバイトを読む。
//!
//! 重なりは [`crate::alias`] が決める。作用の数が変わるので、変換の前後は試験がメモリの模型つきの
//! 問い ([`crate::smt::outcome`]) で確かめる。

use alloc::vec::Vec;

use sake_cpu::Width;

use crate::alias::{disjoint, offsets, same};
use crate::ir::{Bin, Block, Effect, Node, Step, Value};

/// 読み出しの値の出どころ。
#[derive(Clone, Copy)]
enum Source {
    /// 前の読み出しの作用 (除く)。
    Load(usize),
    /// 前の書き込みの値 (読み出しは残す)。
    Store(Value),
}

/// 読み出しの作用ごとの、同じ値の出どころ。
fn sources(block: &Block) -> Vec<Option<Source>> {
    let offsets = offsets(&block.nodes);
    // 読み出しの作用 k の値の位置。
    let node_of = |k: usize| block.nodes.iter().position(|node| *node == Node::Load(u32::try_from(k).unwrap_or(u32::MAX)));
    let mut out: Vec<Option<Source>> = alloc::vec![None; block.effects.len()];
    // 分かっている番地・幅と、そこを読んだときの値の出どころと、その値の位置 (前の読み出しの値は、
    // 後の読み出しの値より前にある時だけ使う)。
    let mut known: Vec<(Value, Width, Source, Option<usize>)> = Vec::new();
    for (k, effect) in block.effects.iter().enumerate() {
        match *effect {
            Effect::Load { width, addr } => {
                let here = node_of(k);
                let earlier = |position: Option<usize>| match (position, here) {
                    (Some(before), Some(after)) => before < after,
                    (None, _) => false,
                    (Some(_), None) => true,
                };
                let found = known.iter().find(|(at, w, source, position)| {
                    *w == width && same(&offsets, *at, addr) && (matches!(source, Source::Store(_)) || earlier(*position))
                });
                match found.map(|(_, _, source, _)| *source) {
                    Some(source) => {
                        if let Some(slot) = out.get_mut(k) {
                            *slot = Some(source);
                        }
                    }
                    None => known.push((addr, width, Source::Load(k), here)),
                }
            }
            Effect::Store { width, addr, value } => {
                known.retain(|(at, w, _, _)| disjoint(&offsets, *at, w.bytes(), addr, width.bytes()));
                known.push((addr, width, Source::Store(value), None));
            }
        }
    }
    out
}

/// 重複した読み出しを除き、書いた値を読む読み出しの値を書いた値にしたブロック。約束の成り立たない
/// ブロックは、そのまま返す。
#[must_use]
pub fn dedupe_loads(block: &Block) -> Block {
    if !block.well_formed() {
        return block.clone();
    }
    let sources = sources(block);
    let removed = |k: usize| matches!(sources.get(k).copied().flatten(), Some(Source::Load(_)));
    // 残す作用の新しい番号。
    let mut renumber: Vec<Option<u32>> = Vec::with_capacity(block.effects.len());
    let mut effects = Vec::new();
    for (k, effect) in block.effects.iter().enumerate() {
        if removed(k) {
            renumber.push(None);
        } else {
            renumber.push(u32::try_from(effects.len()).ok());
            effects.push(*effect);
        }
    }
    // 値を前から作り直す。置き換えた読み出しの値は、出どころの値 (の下位の幅) になる。
    let mut map: Vec<Value> = Vec::with_capacity(block.nodes.len());
    let mut loads: Vec<Option<Value>> = alloc::vec![None; block.effects.len()];
    let mut nodes: Vec<Node> = Vec::with_capacity(block.nodes.len());
    let get = |map: &Vec<Value>, value: Value| map.get(value.index()).copied().unwrap_or(value);
    let next = |nodes: &Vec<Node>| Value(u32::try_from(nodes.len()).unwrap_or(u32::MAX));
    for node in &block.nodes {
        let value = match *node {
            Node::Load(k) => {
                let at = usize::try_from(k).unwrap_or(usize::MAX);
                let width = block.effects.get(at).map_or(Width::W32, |effect| effect.width());
                let source = sources.get(at).copied().flatten();
                let value = match source {
                    Some(Source::Load(j)) => loads.get(j).copied().flatten().unwrap_or_else(|| next(&nodes)),
                    Some(Source::Store(stored)) => match width {
                        Width::W32 => get(&map, stored),
                        Width::W8 | Width::W16 => {
                            let mask = next(&nodes);
                            nodes.push(Node::Const(width.mask()));
                            let low = next(&nodes);
                            nodes.push(Node::Bin(Bin::And, get(&map, stored), mask));
                            low
                        }
                    },
                    None => {
                        let value = next(&nodes);
                        nodes.push(Node::Load(renumber.get(at).copied().flatten().unwrap_or(u32::MAX)));
                        value
                    }
                };
                if let Some(slot) = loads.get_mut(at) {
                    *slot = Some(value);
                }
                value
            }
            Node::Const(_) | Node::Input(_) => {
                let value = next(&nodes);
                nodes.push(*node);
                value
            }
            Node::Bin(op, a, b) => {
                let value = next(&nodes);
                nodes.push(Node::Bin(op, get(&map, a), get(&map, b)));
                value
            }
            Node::Select(c, a, b) => {
                let value = next(&nodes);
                nodes.push(Node::Select(get(&map, c), get(&map, a), get(&map, b)));
                value
            }
        };
        map.push(value);
    }
    let effects = effects
        .into_iter()
        .map(|effect| match effect {
            Effect::Load { width, addr } => Effect::Load { width, addr: get(&map, addr) },
            Effect::Store { width, addr, value } => Effect::Store { width, addr: get(&map, addr), value: get(&map, value) },
        })
        .collect();
    let kept = |end: u32| -> u32 {
        let end = usize::try_from(end).unwrap_or(usize::MAX);
        let count = renumber.iter().take(end).filter(|slot| slot.is_some()).count();
        u32::try_from(count).unwrap_or(u32::MAX)
    };
    let steps = block.steps.iter().map(|step| Step { first: kept(step.first), end: kept(step.end), after: step.after.map(|value| get(&map, value)) }).collect();
    Block { start: block.start, code: block.code, nodes, effects, steps, stop: block.stop }
}
