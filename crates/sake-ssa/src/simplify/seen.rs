//! 値の表の引き方: 同じ値を二度作らないための、ハッシュと置き場。

use alloc::vec::Vec;
use core::hash::{Hash, Hasher};
use sake_num::{Absent, OrAbsent as _};
use crate::ir::{Lanes, Node, Value};
use crate::isa::{Entry, Word};

/// 値の表の中の、共有する値 (読み出しでない値) の索引。開番地法のハッシュ表で、欄は値の番号 + 1
/// (0 は空き)。同じ値は `nodes` で比べる。ブロックごとに値は数百あり、木の表の比較と
/// 確保が簡約の時間の半分近くを占めた (docs/measurements.md「翻訳器の確保を減らす」)。
#[derive(Debug, Default)]
pub(crate) struct Seen {
    pub(super) slots: Vec<u32>,
    pub(super) len: usize,
}

/// 一度の探索の結果。空き欄の位置は、表を成長させるまでだけ使える。
pub(crate) enum Slot {
    Occupied(Value),
    Vacant(usize),
}

/// 値の形の 64 ビットのハッシュ (FxHash と同じ混ぜ方)。
#[derive(Default)]
pub(super) struct Mix(u64);

impl Hasher for Mix {
    #[flux_rs::spec(fn(&mut Self, &[u8]))]
    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.write_u64(u64::from(*byte));
        }
    }

    #[flux_rs::spec(fn(&mut Self, u8))]
    fn write_u8(&mut self, value: u8) {
        self.write_u64(u64::from(value));
    }

    #[flux_rs::spec(fn(&mut Self, u32))]
    fn write_u32(&mut self, value: u32) {
        self.write_u64(u64::from(value));
    }

    #[flux_rs::spec(fn(&mut Self, u64))]
    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x517C_C1B7_2722_0A95);
    }

    #[flux_rs::spec(fn(&mut Self, usize))]
    fn write_usize(&mut self, value: usize) {
        // 64 ビットに収まらない機械では全てのバイトを混ぜる (値を失わない)。
        match u64::try_from(value) {
            Ok(value) => self.write_u64(value),
            Err(_) => self.write(&value.to_ne_bytes()),
        }
    }

    #[flux_rs::spec(fn(&mut Self, isize))]
    fn write_isize(&mut self, value: isize) {
        match i64::try_from(value) {
            Ok(value) => self.write_u64(u64::from_ne_bytes(value.to_ne_bytes())),
            Err(_) => self.write(&value.to_ne_bytes()),
        }
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

impl Seen {
    /// `count` 個の値を、欄を増やさずに覚えられる空の索引 (欄の数は 2 の冪で、`count` の倍以上)。
    pub(crate) fn with_room(count: usize) -> Seen {
        let size = count.saturating_mul(2).saturating_add(1).checked_next_power_of_two().absent(Absent::OutOfRange, 64).max(64);
        Seen { slots: alloc::vec![0; size], len: 0 }
    }

    /// `node` の欄の番号の始まり (欄の数 `mask + 1` は 2 の冪)。
    ///
    /// 式の節は番号二つずつを一語に並べて混ぜる。フィールドごとに混ぜるより乗算の回数が少なく、
    /// 連続した値の番号でも上位のビットが十分に散る。定数・入力・パックの節は形が機械ごとに違うので通常のハッシュを使う。
    pub(crate) fn start<W: Hash, I: Hash, V: Hash>(node: Node<W, I, V>, mask: usize) -> usize {
        const BIN: u64 = 3 << 32;
        const UN: u64 = 4 << 32;
        const SELECT: u64 = 5 << 32;
        const WIDE: u64 = 6 << 32;
        let pair = |a: Value, b: Value| u64::from(a.0) | u64::from(b.0) << 32;
        let two = |x: u64, y: u64| {
            let mut mix = Mix::default();
            mix.write_u64(x);
            mix.write_u64(y);
            mix.finish()
        };
        let hash = match node {
            Node::Bin(op, a, b) => two(pair(a, b), BIN | op.code()),
            Node::Un(op, a) => two(u64::from(a.0), UN | op.code()),
            Node::Select(c, a, b) => two(pair(c, a), u64::from(b.0) | SELECT),
            Node::Wide(op, hi, lo, divisor) => two(pair(hi, lo), u64::from(divisor.0) | WIDE | op.code() << 40),
            Node::Const(_) | Node::Input(_) | Node::Load(_) | Node::Packed(_) => {
                let mut mix = Mix::default();
                node.hash(&mut mix);
                mix.finish()
            }
        };
        // 上のビットほどよく混ざる。
        let [a, b, c, d, ..] = hash.to_be_bytes();
        crate::ir::position(u32::from_be_bytes([a, b, c, d])) & mask
    }

    /// `nodes` の中で `node` と同じ値か、新しい値を置く空き欄。
    pub(crate) fn entry<W: Word, I: Entry, V: Lanes>(&self, nodes: &[Node<W, I, V>], node: Node<W, I, V>) -> Option<Slot> {
        let mask = self.slots.len().checked_sub(1)?;
        let mut at = Seen::start(node, mask);
        loop {
            let slot = *self.slots.get(at)?;
            let Some(index) = slot.checked_sub(1) else { return Some(Slot::Vacant(at)) };
            let value = Value(index);
            if nodes.get(value.index()) == Some(&node) {
                return Some(Slot::Occupied(value));
            }
            at = at.wrapping_add(1) & mask;
        }
    }

    /// 値 `value` (`nodes` の中の `node`) を覚える。`entry` で無いと分かった後に呼ぶ。成長すると
    /// 欄の位置が変わるので、その場合だけ `vacant` を捨てて探し直す。
    #[flux_rs::spec(fn(&mut Self, &[Node<W, I, V>], Node<W, I, V>, Value, Option<usize>))]
    pub(crate) fn insert<W: Word, I: Entry, V: Lanes>(&mut self, nodes: &[Node<W, I, V>], node: Node<W, I, V>, value: Value, vacant: Option<usize>) {
        let vacant = if self.len.saturating_mul(2) >= self.slots.len() {
            self.grow(nodes);
            None
        } else {
            vacant
        };
        if let Some(slot) = vacant.and_then(|at| self.slots.get_mut(at)) {
            *slot = value.0.saturating_add(1);
        } else {
            self.place(node, value);
        }
        self.len = self.len.saturating_add(1);
    }

    /// `node` の始まりの欄から順に見た最初の空きの欄に `value` の番号 + 1 を入れる。欄が無ければ何もしない。
    pub(crate) fn place<W: Hash, I: Hash, V: Hash>(&mut self, node: Node<W, I, V>, value: Value) {
        let Some(mask) = self.slots.len().checked_sub(1) else { return };
        let mut at = Seen::start(node, mask);
        while let Some(slot) = self.slots.get_mut(at) {
            if *slot == 0 {
                *slot = value.0.saturating_add(1);
                return;
            }
            at = at.wrapping_add(1) & mask;
        }
    }

    /// 欄を倍にして入れ直す (64 欄から)。
    #[flux_rs::spec(fn(&mut Self, &[Node<W, I, V>]))]
    pub(crate) fn grow<W: Word, I: Entry, V: Lanes>(&mut self, nodes: &[Node<W, I, V>]) {
        let size = self.slots.len().saturating_mul(2).max(64);
        let old = core::mem::replace(&mut self.slots, alloc::vec![0; size]);
        for slot in old {
            if let Some(index) = slot.checked_sub(1)
                && let Some(node) = nodes.get(Value(index).index())
            {
                self.place(*node, Value(index));
            }
        }
    }
}
