//! 簡約: 定数の畳み込み、恒等式、共通部分式の共有、使われない値の除去。
//!
//! 作用 (数・順・種類・幅) と statepoint の数は変えない。値の順は保ち、置き換える値はどれも
//! 元の値と同じか早い時に決まるので、[`Block::well_formed`] の約束も保つ。変換の前後の同値は
//! 試験が SMT のソルバで確かめる ([`crate::smt`])。

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use crate::ir::{Bin, Block, Effect, Node, Step, Value};

/// 簡約したブロック。約束の成り立たないブロックは、そのまま返す。
#[must_use]
pub fn simplify(block: &Block) -> Block {
    if !block.well_formed() {
        return block.clone();
    }
    let folded = fold(block);
    sweep(&folded)
}

/// 新しい値の表を作る途中。
#[derive(Default)]
struct Table {
    nodes: Vec<Node>,
    seen: BTreeMap<Node, Value>,
}

impl Table {
    fn node(&self, value: Value) -> Option<Node> {
        self.nodes.get(value.index()).copied()
    }

    fn constant(&self, value: Value) -> Option<u32> {
        match self.node(value)? {
            Node::Const(k) => Some(k),
            Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Select(..) => None,
        }
    }

    /// 値を足す (同じ値が既にあればそれを使う)。読み出しの値は作用ごとに一つなので共有しない。
    fn add(&mut self, node: Node) -> Value {
        if let Some(found) = self.seen.get(&node) {
            return *found;
        }
        let value = Value(u32::try_from(self.nodes.len()).unwrap_or(u32::MAX));
        self.nodes.push(node);
        if !matches!(node, Node::Load(_)) {
            self.seen.insert(node, value);
        }
        value
    }

    /// 二項演算を簡約して足す。
    fn bin(&mut self, op: Bin, a: Value, b: Value) -> Value {
        // 定数を右へ寄せる (共有と恒等式のため)。
        let (a, b) = if op.commutes() && self.constant(a).is_some() && self.constant(b).is_none() { (b, a) } else { (a, b) };
        match (self.constant(a), self.constant(b)) {
            (Some(x), Some(y)) => return self.add(Node::Const(op.apply(x, y))),
            (None, Some(k)) => {
                if let Some(value) = self.identity(op, a, k) {
                    return value;
                }
            }
            (Some(_) | None, None) => {}
        }
        if a == b {
            match op {
                Bin::And | Bin::Or => return a,
                Bin::Sub | Bin::Xor | Bin::Ult | Bin::Slt => return self.add(Node::Const(0)),
                Bin::Eq => return self.add(Node::Const(1)),
                Bin::Add | Bin::Shl | Bin::Shr | Bin::Sar => {}
            }
        }
        self.add(Node::Bin(op, a, b))
    }

    /// `a op k` (k は定数) が既にある値になるなら、その値。
    fn identity(&mut self, op: Bin, a: Value, k: u32) -> Option<Value> {
        match (op, k) {
            (Bin::Add | Bin::Sub | Bin::Or | Bin::Xor, 0) => Some(a),
            (Bin::Shl | Bin::Shr | Bin::Sar, k) if k % 32 == 0 => Some(a),
            (Bin::And, u32::MAX) => Some(a),
            (Bin::And, 0) => Some(self.add(Node::Const(0))),
            (Bin::Or, u32::MAX) => Some(self.add(Node::Const(u32::MAX))),
            (Bin::Ult, 0) => Some(self.add(Node::Const(0))),
            (Bin::And, k) => self.mask(a, k),
            _other => None,
        }
    }

    /// `a & k`: `a` が `x & j` なら `x & (j & k)`、`a` の値が既に `k` の中なら `a`。
    fn mask(&mut self, a: Value, k: u32) -> Option<Value> {
        let reach = self.reach(a)?;
        if reach & !k == 0 {
            return Some(a);
        }
        if let Some(Node::Bin(Bin::And, x, j)) = self.node(a)
            && let Some(j) = self.constant(j)
        {
            let both = self.add(Node::Const(j & k));
            return Some(self.add(Node::Bin(Bin::And, x, both)));
        }
        None
    }

    /// 値が立てうるビット (分からなければ `None`)。
    fn reach(&self, a: Value) -> Option<u32> {
        match self.node(a)? {
            Node::Const(k) => Some(k),
            Node::Bin(Bin::And, x, y) => match (self.constant(x), self.constant(y)) {
                (Some(k), _) | (_, Some(k)) => Some(k),
                (None, None) => None,
            },
            Node::Bin(Bin::Eq | Bin::Ult | Bin::Slt, _, _) => Some(1),
            Node::Input(_) | Node::Load(_) | Node::Select(..) | Node::Bin(..) => None,
        }
    }

    fn select(&mut self, c: Value, a: Value, b: Value) -> Value {
        if let Some(k) = self.constant(c) {
            return if k != 0 { a } else { b };
        }
        if a == b {
            return a;
        }
        self.add(Node::Select(c, a, b))
    }
}

/// 前から一度だけ見て、畳み込み・恒等式・共有を行う。
fn fold(block: &Block) -> Block {
    let mut table = Table::default();
    let mut map: Vec<Value> = Vec::with_capacity(block.nodes.len());
    let get = |map: &Vec<Value>, value: Value| map.get(value.index()).copied().unwrap_or(value);
    for node in &block.nodes {
        let value = match *node {
            Node::Const(_) | Node::Input(_) | Node::Load(_) => table.add(*node),
            Node::Bin(op, a, b) => table.bin(op, get(&map, a), get(&map, b)),
            Node::Select(c, a, b) => table.select(get(&map, c), get(&map, a), get(&map, b)),
        };
        map.push(value);
    }
    rebuild(block, table.nodes, |value| get(&map, value))
}

/// 作用と statepoint の値を `map` で置き換えたブロック。
fn rebuild(block: &Block, nodes: Vec<Node>, map: impl Fn(Value) -> Value) -> Block {
    let effects = block
        .effects
        .iter()
        .map(|effect| match *effect {
            Effect::Load { width, addr } => Effect::Load { width, addr: map(addr) },
            Effect::Store { width, addr, value } => Effect::Store { width, addr: map(addr), value: map(value) },
        })
        .collect();
    let steps = block.steps.iter().map(|step| Step { after: step.after.map(&map), ..*step }).collect();
    Block { start: block.start, code: block.code, nodes, effects, steps, stop: block.stop }
}

/// 作用と statepoint から辿れない値を除く。
fn sweep(block: &Block) -> Block {
    let mut live = alloc::vec![false; block.nodes.len()];
    for root in block.roots() {
        if let Some(slot) = live.get_mut(root.index()) {
            *slot = true;
        }
    }
    for at in (0..block.nodes.len()).rev() {
        if !live.get(at).copied().unwrap_or(false) {
            continue;
        }
        let operands = match block.nodes.get(at).copied() {
            Some(Node::Bin(_, a, b)) => [Some(a), Some(b), None],
            Some(Node::Select(c, a, b)) => [Some(c), Some(a), Some(b)],
            Some(Node::Const(_) | Node::Input(_) | Node::Load(_)) | None => [None, None, None],
        };
        for operand in operands.into_iter().flatten() {
            if let Some(slot) = live.get_mut(operand.index()) {
                *slot = true;
            }
        }
    }
    let mut map: Vec<Value> = Vec::with_capacity(block.nodes.len());
    let mut nodes = Vec::new();
    let get = |map: &Vec<Value>, value: Value| map.get(value.index()).copied().unwrap_or(value);
    for (node, keep) in block.nodes.iter().zip(&live) {
        map.push(Value(u32::try_from(nodes.len()).unwrap_or(u32::MAX)));
        if *keep {
            nodes.push(match *node {
                Node::Const(_) | Node::Input(_) | Node::Load(_) => *node,
                Node::Bin(op, a, b) => Node::Bin(op, get(&map, a), get(&map, b)),
                Node::Select(c, a, b) => Node::Select(get(&map, c), get(&map, a), get(&map, b)),
            });
        }
    }
    rebuild(block, nodes, |value| get(&map, value))
}
