//! 簡約: 定数の畳み込み、恒等式、共通部分式の共有、使われない値の除去。
//!
//! 作用 (数・順・種類・幅) と statepoint の数は変えない。値の順は保ち、置き換える値はどれも
//! 元の値と同じか早い時に決まるので、[`Block::well_formed`] の約束も保つ。変換の前後の同値は
//! 試験が SMT のソルバで確かめる ([`crate::smt`])。

use alloc::vec::Vec;
use core::hash::{Hash, Hasher};

use sake_num::{Absent, OrAbsent as _};
use crate::ir::vector::Folded;
use crate::ir::{Bin, Block, Lanes, Node, NodeOf, Step, Un, Value, Wide};
use crate::isa::{Action, Isa, Entry, Statepoint, Word, amount};

mod divide;
#[cfg(test)]
mod tests;

pub use self::divide::{UnsignedMagic, signed_magic, unsigned_magic};

/// 簡約したブロック。約束の成り立たないブロックは、そのまま返す。
///
/// # 契約
/// - 後: 定数の畳み込み・恒等式・共通部分式の共有・使われない値の除去をしたブロック。作用 (数・順・種類・幅) と statepoint の数は変えず、約束 (Block::well_formed) を保ち、どの入口の状態とメモリでも元と同じ値になる。約束の成り立たないブロックはそのまま @test(simplify_is_equivalent_on_random_blocks) @test(simplify_is_equivalent_on_guest_code) @test(lifted_blocks_and_their_rewrites_match_the_reference)
#[must_use]
pub fn simplify<M: Isa>(block: &Block<M>) -> Block<M> {
    if !block.well_formed() {
        return block.clone();
    }
    let Some((nodes, map)) = fold(block) else { return block.clone() };
    let folded = rebuild(block, nodes, |value| mapped(&map, value));
    sweep(folded, map)
}

/// 所有するブロックを簡約する。作用と statepoint の領域を使い回す。
/// # 契約
/// - 後: simplify と同じブロック (約束の成り立たないブロックもそのまま) @test(simplify_is_equivalent_on_random_blocks) @test(lifted_blocks_and_their_rewrites_match_the_reference)
#[must_use]
pub fn simplify_owned<M: Isa>(block: Block<M>) -> Block<M> {
    simplify_owned_recycling(block, None)
}

/// 所有するブロックの簡約。置き換えた古い節の領域を、次の持ち上げのため空にして返す。
/// 大きなブロックの確保領域を引きずらない (4096 節まで)。
/// # 契約
/// - 後: simplify_owned と同じブロック。簡約に成功したときだけ有界の空の領域を返す @test(recycled_nodes_do_not_change_lift_or_simplify)
/// - 変える: recycle (指定時)
#[must_use]
pub fn simplify_owned_recycling<M: Isa>(mut block: Block<M>, recycle: Option<&mut Vec<NodeOf<M>>>) -> Block<M> {
    if !block.well_formed() {
        return block;
    }
    let Some((nodes, map)) = fold(&block) else { return block };
    let mut old = core::mem::replace(&mut block.nodes, nodes);
    if let Some(recycle) = recycle
        && old.capacity() <= 4096
    {
        old.clear();
        *recycle = old;
    } else {
        drop(old);
    }
    remap_refs(&mut block, &map);
    sweep(block, map)
}

/// 新しい値の表を作る途中。
#[derive(Default)]
struct Table<W, I, V> {
    nodes: Vec<Node<W, I, V>>,
    // 値ごとの立てうるビット。既に作った節は不変なので一度だけ計算する。
    reached: Vec<W>,
    seen: Seen,
    // 0 と 1 は頻繁に現れるので、共有表を引かずに番号を覚える。
    zero: Option<Value>,
    one: Option<Value>,
    /// 値の番号が 32 ビットに収まらなくなった (畳み込みをやめ、ブロックを変えない)。
    full: bool,
}

/// 値の表の中の、共有する値 (読み出しでない値) の索引。開番地法のハッシュ表で、欄は値の番号 + 1
/// (0 は空き)。同じ値は `nodes` で比べる。ブロックごとに値は数百あり、木の表の比較と
/// 確保が簡約の時間の半分近くを占めた (docs/measurements.md「翻訳器の確保を減らす」)。
#[derive(Default)]
struct Seen {
    slots: Vec<u32>,
    len: usize,
}

/// 一度の探索の結果。空き欄の位置は、表を成長させるまでだけ使える。
enum Slot {
    Occupied(Value),
    Vacant(usize),
}

/// 値の形の 64 ビットのハッシュ (FxHash と同じ混ぜ方)。
#[derive(Default)]
struct Mix(u64);

impl Hasher for Mix {
    ///
    /// 篩型で絞らない: 混ぜるバイトはどの並びでも (混ざりは全ての値で定義できる)
    #[flux_rs::spec(fn(&mut Self, &[u8]))]
    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.write_u64(u64::from(*byte));
        }
    }

    ///
    /// 篩型で絞らない: 混ぜる値はどの値でも
    #[flux_rs::spec(fn(&mut Self, u8))]
    fn write_u8(&mut self, value: u8) {
        self.write_u64(u64::from(value));
    }

    ///
    /// 篩型で絞らない: 混ぜる値はどの値でも
    #[flux_rs::spec(fn(&mut Self, u32))]
    fn write_u32(&mut self, value: u32) {
        self.write_u64(u64::from(value));
    }

    ///
    /// 篩型で絞らない: 混ぜる値はどの値でも
    #[flux_rs::spec(fn(&mut Self, u64))]
    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x517C_C1B7_2722_0A95);
    }

    ///
    /// 篩型で絞らない: 混ぜる値はどの値でも
    #[flux_rs::spec(fn(&mut Self, usize))]
    fn write_usize(&mut self, value: usize) {
        // 64 ビットに収まらない機械では全てのバイトを混ぜる (値を失わない)。
        match u64::try_from(value) {
            Ok(value) => self.write_u64(value),
            Err(_) => self.write(&value.to_ne_bytes()),
        }
    }

    ///
    /// 篩型で絞らない: 混ぜる値はどの値でも
    #[flux_rs::spec(fn(&mut Self, isize))]
    fn write_isize(&mut self, value: isize) {
        match i64::try_from(value) {
            Ok(value) => self.write_u64(u64::from_ne_bytes(value.to_ne_bytes())),
            Err(_) => self.write(&value.to_ne_bytes()),
        }
    }

    ///
    /// 篩型で絞らない: 混ざった値はどの値でも (索引の位置にしか使わない)
    fn finish(&self) -> u64 {
        self.0
    }
}

impl Seen {
    /// `count` 個の値を、欄を増やさずに覚えられる空の索引 (欄の数は 2 の冪で、`count` の倍以上)。
    fn with_room(count: usize) -> Seen {
        let size = count.saturating_mul(2).saturating_add(1).checked_next_power_of_two().absent(Absent::OutOfRange, 64).max(64);
        Seen { slots: alloc::vec![0; size], len: 0 }
    }

    /// `node` の欄の番号の始まり (欄の数 `mask + 1` は 2 の冪)。
    fn start<W: Hash, I: Hash, V: Hash>(node: Node<W, I, V>, mask: usize) -> usize {
        let mut mix = Mix::default();
        node.hash(&mut mix);
        // 上のビットほどよく混ざる。
        let [a, b, c, d, ..] = mix.finish().to_be_bytes();
        crate::ir::position(u32::from_be_bytes([a, b, c, d])) & mask
    }

    /// `nodes` の中で `node` と同じ値か、新しい値を置く空き欄。
    fn entry<W: Word, I: Entry, V: Lanes>(&self, nodes: &[Node<W, I, V>], node: Node<W, I, V>) -> Option<Slot> {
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
    fn insert<W: Word, I: Entry, V: Lanes>(&mut self, nodes: &[Node<W, I, V>], node: Node<W, I, V>, value: Value, vacant: Option<usize>) {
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
    fn place<W: Hash, I: Hash, V: Hash>(&mut self, node: Node<W, I, V>, value: Value) {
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
    fn grow<W: Word, I: Entry, V: Lanes>(&mut self, nodes: &[Node<W, I, V>]) {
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

impl<W: Word, I: Entry, V: Lanes> Table<W, I, V> {
    /// 新しい表の値 `value` の定義。
    fn node(&self, value: Value) -> Option<Node<W, I, V>> {
        self.nodes.get(value.index()).copied()
    }

    /// 定数の値。
    fn constant(&self, value: Value) -> Option<W> {
        self.node(value)?.constant()
    }

    /// 32 ビットの定数 `k` を一語へ 0 で広げた値の番号。
    #[flux_rs::spec(fn(&mut Self, u32) -> Value)]
    fn constant_value(&mut self, k: u32) -> Value {
        self.add(Node::Const(W::from(k)))
    }

    /// 値を足す (同じ値が既にあればそれを使う)。読み出しの値は作用ごとに一つなので共有しない。
    fn add(&mut self, node: Node<W, I, V>) -> Value {
        let Some(value) = Value::at(self.nodes.len()) else {
            self.full = true;
            return Value(u32::MAX);
        };
        if matches!(node, Node::Load(_)) {
            self.nodes.push(node);
            self.reached.push(W::MAX);
            return value;
        }
        if let Node::Const(k) = node {
            let zero = k == W::from(0);
            if zero || k == W::from(1) {
                let cached = if zero { self.zero } else { self.one };
                if let Some(found) = cached {
                    return found;
                }
                self.nodes.push(node);
                self.reached.push(k);
                if zero {
                    self.zero = Some(value);
                } else {
                    self.one = Some(value);
                }
                return value;
            }
        }
        let vacant = match self.seen.entry(&self.nodes, node) {
            Some(Slot::Occupied(found)) => return found,
            Some(Slot::Vacant(at)) => Some(at),
            None => None,
        };
        let reach = self.reach_of(node);
        self.nodes.push(node);
        self.reached.push(reach);
        self.seen.insert(&self.nodes, node, value, vacant);
        value
    }

    /// 二項演算を簡約して足す。
    fn bin(&mut self, op: Bin, a: Value, b: Value) -> Value {
        // 定数を右へ寄せる (共有と恒等式のため)。
        let (a, b) = if op.commutes() && self.constant(a).is_some() && self.constant(b).is_none() { (b, a) } else { (a, b) };
        if op == Bin::Sub
            && self.constant(a) == Some(W::from(0))
            && let Some(value) = self.negated_sign(b)
        {
            return value;
        }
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
                Bin::Sub | Bin::Xor | Bin::Ult | Bin::Slt => return self.constant_value(0),
                Bin::Eq => return self.constant_value(1),
                Bin::Add | Bin::Shl | Bin::Shr | Bin::Sar | Bin::Mul | Bin::MulHigh | Bin::MulHighU => {}
            }
        }
        self.add(Node::Bin(op, a, b))
    }

    /// `a op k` (k は定数) が既にある値になるなら、その値。
    ///
    /// # 契約
    /// - 拒む: 恒等式の当てはまらない形なら `None`
    /// - 後: `a op k` (k は定数) と同じ値になる、既にあるか定数の値 @test(simplify_is_equivalent_on_random_blocks) @test(shifts_undone_by_a_right_shift_disappear_only_when_nothing_overflows)
    /// - 変える: self.full, self.nodes, self.seen
    ///
    /// 篩型で絞らない: 定数はどの値でも (恒等式は値ごとに調べる)
    #[flux_rs::spec(fn(&mut Self, Bin, Value, W) -> Option<Value>)]
    fn identity(&mut self, op: Bin, a: Value, k: W) -> Option<Value> {
        let (zero, all) = (k == W::from(0), k == W::MAX);
        match op {
            Bin::Add | Bin::Sub | Bin::Or | Bin::Xor if zero => Some(a),
            Bin::Or if all => Some(self.add(Node::Const(W::MAX))),
            Bin::And if all => Some(a),
            Bin::And | Bin::Ult | Bin::Mul | Bin::MulHigh | Bin::MulHighU if zero => Some(self.constant_value(0)),
            Bin::Mul if k == W::from(1) => Some(a),
            Bin::Shl | Bin::Shr | Bin::Sar if amount(k) == 0 => Some(a),
            Bin::And => self.mask(a, k),
            Bin::Shr => self.unshift(a, amount(k)).or_else(|| self.drop_shifted_out(a, amount(k))),
            Bin::Add | Bin::Sub | Bin::Or | Bin::Xor | Bin::Shl | Bin::Sar | Bin::Eq | Bin::Ult | Bin::Slt | Bin::Mul | Bin::MulHigh | Bin::MulHighU => None,
        }
    }

    /// `a & k`: `a` の値が既に `k` の中なら `a`、`k` の外にしか立たないなら 0、`a` が `x & j` なら `x & (j & k)`、`a` が `x | y` で両方の
    /// `& k` が簡約できれば `(x & k) | (y & k)`。
    ///
    /// フラグの合成 (`(前のフラグ & 残すビット) | (新しいフラグ & 書くビット)`) を次の命令がまた `& 残すビット`
    /// で選ぶとき、`|` の中へ配ると、書き直されたフラグの計算 (前の命令のパリティ・補助桁・あふれ) が
    /// 使われなくなって消える。
    ///
    /// # 契約
    /// - 拒む: `a` の立てうるビットが分からず、`a` が定数とのビットごとの積でも、両方の `& k` が簡約できる `|` でもなければ `None`
    /// - 後: `a & k` と同じ値: `a` の値が既に `k` の中なら `a`、`k` の外にしか立たないなら 0、`a` が `x & j` なら `x & (j & k)` を簡約した値、`a` が `x | y` で `x & k` と `y & k` がどちらも新しい `& k` の節にならなければ、その `|` を簡約した値 @test(simplify_is_equivalent_on_random_blocks) @test(shifts_undone_by_a_right_shift_disappear_only_when_nothing_overflows)
    /// - 変える: self.full, self.nodes, self.seen
    ///
    /// 篩型で絞らない: 覆うビットはどの並びでも
    #[flux_rs::spec(fn(&mut Self, Value, W) -> Option<Value>)]
    fn mask(&mut self, a: Value, k: W) -> Option<Value> {
        let reach = self.reach(a);
        if reach & !k == W::from(0) {
            return Some(a);
        }
        if reach & k == W::from(0) {
            return Some(self.constant_value(0));
        }
        match self.node(a) {
            Some(Node::Bin(Bin::And, x, j)) => {
                let j = self.constant(j)?;
                // `j & k` が 0 や `x` の届くビットを覆うこともあるので、もう一度簡約する (しないと、二度目の
                // 簡約が畳む値が残る)。
                let both = self.add(Node::Const(j & k));
                Some(self.bin(Bin::And, x, both))
            }
            Some(Node::Bin(Bin::Or, x, y)) => {
                let kv = self.add(Node::Const(k));
                let xk = self.bin(Bin::And, x, kv);
                let yk = self.bin(Bin::And, y, kv);
                // どちらかが新しい `& k` の節のままなら配らない (節が増えるだけ)。作った節は使われなければ掃く。
                if self.node(xk) == Some(Node::Bin(Bin::And, x, kv)) || self.node(yk) == Some(Node::Bin(Bin::And, y, kv)) {
                    return None;
                }
                Some(self.bin(Bin::Or, xk, yk))
            }
            // `(x >> c) & k` は `x` の `k << c` のビットだけを見る (`k` の上の方は一語の外から来る 0 なので落としてよい)。
            // `x & (k << c)` が簡約できたときだけ、その値をずらし直す。
            Some(Node::Bin(Bin::Shr, x, by)) => {
                let c = amount(self.constant(by)?);
                let narrowed = self.mask(x, k.wrapping_shl(c))?;
                if narrowed == x {
                    return None;
                }
                let shifted = self.bin(Bin::Shr, narrowed, by);
                let kv = self.add(Node::Const(k));
                Some(self.bin(Bin::And, shifted, kv))
            }
            Some(Node::Const(_) | Node::Un(..) | Node::Input(_) | Node::Load(_) | Node::Select(..) | Node::Bin(..) | Node::Wide(..) | Node::Packed(_)) | None => None,
        }
    }

    /// `a >> c`: `a` が `y << c` で、`y` の立てうるビットが左へ `c` ずらしても溢れないなら `y`。
    ///
    /// # 契約
    /// - 拒む: `a` が同じ量の左シフトでないか、`y` の立てうるビットが分からないか溢れるなら `None`
    /// - 後: `a >> c` と同じ値 `y` @test(shifts_undone_by_a_right_shift_disappear_only_when_nothing_overflows)
    ///
    /// 篩型で絞らない: ずらす量はどの値でも (一語のビットの数で割った余りと比べる)
    fn unshift(&self, a: Value, c: u32) -> Option<Value> {
        let Some(Node::Bin(Bin::Shl, y, by)) = self.node(a) else { return None };
        if amount(self.constant(by)?) != c || self.reach(y).leading_zeros() < c {
            return None;
        }
        Some(y)
    }

    /// `a >> c`: 右へ落ちる下位 `c` ビットを `a` から取り除けるなら、取り除いた値の `>> c`。
    ///
    /// # 契約
    /// - 前: `c` は一語のビットの数より小さい (identity が割った余りを渡す) @caller
    /// - 拒む: `a & (!0 << c)` が `a` より簡単にならないなら `None`
    /// - 後: `a >> c` と同じ値 @test(shifts_undone_by_a_right_shift_disappear_only_when_nothing_overflows)
    /// - 変える: self.full, self.nodes, self.seen
    ///
    /// 篩型で絞らない: 上限は一語のビットの数で、型ごとの定数は篩型に書けない
    #[flux_rs::spec(fn(&mut Self, Value, u32) -> Option<Value>)]
    fn drop_shifted_out(&mut self, a: Value, c: u32) -> Option<Value> {
        let narrowed = self.mask(a, W::MAX.wrapping_shl(c))?;
        if narrowed == a {
            return None;
        }
        let by = self.constant_value(c);
        Some(self.bin(Bin::Shr, narrowed, by))
    }

    /// `0 - (x >> (BITS - 1))` (論理シフトで取り出した符号のビットの符号を反す。CDQ の EDX) は `x` の BITS - 1 の算術シフト。
    ///
    /// # 契約
    /// - 拒む: `b` が BITS - 1 (BITS で割った余り) の論理シフトでなければ `None`
    /// - 後: `0 - b` と同じ値: `b` が `x >> (BITS - 1)` (論理シフト) なら `x` を BITS - 1 だけ算術シフトした値 @test(a_negated_sign_bit_is_an_arithmetic_shift)
    /// - 変える: self.full, self.nodes, self.seen
    fn negated_sign(&mut self, b: Value) -> Option<Value> {
        let Node::Bin(Bin::Shr, x, by) = self.node(b)? else { return None };
        if !top(self.constant(by)?) {
            return None;
        }
        Some(self.bin(Bin::Sar, x, by))
    }

    /// 値が立てうるビット (分からなければ全ビット)。未知も全ビットの定数も同じ上からの見積もり。
    fn reach(&self, a: Value) -> W {
        self.reached.get(a.index()).copied().absent(Absent::PastEnd, W::MAX)
    }

    /// 新しい節の事実は、先に確定したオペランドの事実だけから求める。
    fn reach_of(&self, node: Node<W, I, V>) -> W {
        match node {
            Node::Const(k) => k,
            Node::Bin(Bin::And, x, y) => self.constant(x).or_else(|| self.constant(y)).absent(Absent::NotFound, W::MAX),
            Node::Bin(Bin::Eq | Bin::Ult | Bin::Slt, _, _) | Node::Wide(Wide::OverU | Wide::OverS, ..) => W::from(1),
            Node::Un(..) => W::from((W::BITS << 1).wrapping_sub(1)),
            Node::Bin(Bin::Or | Bin::Xor, x, y) | Node::Select(_, x, y) => self.reach(x) | self.reach(y),
            Node::Bin(Bin::Shl, x, by) => self.constant(by).map(|by| self.reach(x).wrapping_shl(by.low())).absent(Absent::NotFound, W::MAX),
            Node::Bin(Bin::Shr, x, by) => self.constant(by).map(|by| self.reach(x).wrapping_shr(by.low())).absent(Absent::NotFound, W::MAX),
            Node::Input(_) | Node::Load(_) | Node::Bin(Bin::Add | Bin::Sub | Bin::Sar | Bin::Mul | Bin::MulHigh | Bin::MulHighU, _, _) | Node::Wide(Wide::DivU | Wide::RemU | Wide::DivS | Wide::RemS, ..) | Node::Packed(_) => W::MAX,
        }
    }

    /// `op a` と同じ値の番号。`a` が定数なら畳む。
    fn un(&mut self, op: Un, a: Value) -> Value {
        match self.constant(a) {
            Some(k) => self.add(Node::Const(op.apply(k))),
            None => self.add(Node::Un(op, a)),
        }
    }

    /// # 契約
    /// - 後: `hi:lo` を `divisor` で割る演算 `op` と同じ値の番号。全てが定数なら畳み、被除数が一語に収まり除数が定数なら掛け算とシフトにする @test(simplify_is_equivalent_on_random_blocks) @test(constant_divisions_become_multiplications)
    /// - 変える: self.full, self.nodes, self.seen
    fn wide(&mut self, op: Wide, hi: Value, lo: Value, divisor: Value) -> Value {
        match (self.constant(hi), self.constant(lo), self.constant(divisor)) {
            (Some(h), Some(l), Some(d)) => self.add(Node::Const(op.apply(h, l, d))),
            _unknown => self.divide_by_constant(op, hi, lo, divisor).absent_with(Absent::Declined, || self.add(Node::Wide(op, hi, lo, divisor))),
        }
    }

    /// 128 ビットの値の演算 `op` と同じ値の番号。
    fn packed(&mut self, op: V) -> Value {
        let defined = |value: Value| match self.node(value) {
            Some(Node::Packed(op)) => Some(op),
            Some(_) | None => None,
        };
        match op.fold(defined, |value| self.constant(value).map(W::long)) {
            Folded::Same(value) => value,
            Folded::Word(value) => self.add(Node::Const(W::truncate(u128::from(value)))),
            Folded::New(op) => self.add(Node::Packed(op)),
        }
    }

    /// `c` で選ぶ値と同じ値の番号。`c` が定数か両方が同じならその値。
    fn select(&mut self, c: Value, a: Value, b: Value) -> Value {
        if let Some(k) = self.constant(c) {
            return if k == W::from(0) { b } else { a };
        }
        if a == b {
            return a;
        }
        self.add(Node::Select(c, a, b))
    }
}

/// 定数 `k` だけ右へずらすと最上位のビットだけが残るか。
fn top<W: Word>(k: W) -> bool {
    amount(k) == W::BITS.wrapping_sub(1)
}

/// 既に処理した値の新しい番号。
fn mapped(map: &[Value], value: Value) -> Value {
    map.get(value.index()).copied().absent(Absent::PastEnd, value)
}

/// 前から一度だけ見て、畳み込み・恒等式・共有を行う。
fn fold<M: Isa>(block: &Block<M>) -> Option<(Vec<NodeOf<M>>, Vec<Value>)> {
    let mut table = Table { nodes: Vec::with_capacity(block.nodes.len()), reached: Vec::with_capacity(block.nodes.len()), seen: Seen::with_room(block.nodes.len()), zero: None, one: None, full: false };
    let mut map: Vec<Value> = Vec::with_capacity(block.nodes.len());
    for node in &block.nodes {
        let value = match *node {
            Node::Const(_) | Node::Input(_) => table.add(*node),
            Node::Load(effect) => {
                let value = table.add(*node);
                // 作用が返す値は Action::loaded_bits の幅から 0 で広げられる (SMT の読み出しも同じ)。
                let bits = block.effects.get(effect.index()).map(|effect| effect.loaded_bits()).absent(Absent::PastEnd, M::Word::BITS);
                let mask = if bits == 0 {
                    M::Word::from(0)
                } else if bits < M::Word::BITS {
                    M::Word::MAX.wrapping_shr(M::Word::BITS.saturating_sub(bits))
                } else {
                    M::Word::MAX
                };
                if let Some(reached) = table.reached.get_mut(value.index()) {
                    *reached = mask;
                }
                value
            }
            Node::Bin(op, a, b) => table.bin(op, mapped(&map, a), mapped(&map, b)),
            Node::Un(op, a) => table.un(op, mapped(&map, a)),
            Node::Select(c, a, b) => table.select(mapped(&map, c), mapped(&map, a), mapped(&map, b)),
            Node::Wide(op, hi, lo, divisor) => table.wide(op, mapped(&map, hi), mapped(&map, lo), mapped(&map, divisor)),
            Node::Packed(op) => table.packed(op.map(|value| mapped(&map, value))),
        };
        map.push(value);
    }
    if table.full {
        return None;
    }
    // 共有の索引はもう引かない。作用と statepoint の新しい列を確保する前にその分を返す。
    drop(table.seen);
    Some((table.nodes, map))
}

/// 作用と statepoint の値を `map` で置き換えたブロック。
fn rebuild<M: Isa>(block: &Block<M>, nodes: Vec<NodeOf<M>>, map: impl Fn(Value) -> Value) -> Block<M> {
    let effects = block.effects.iter().map(|effect| effect.map(&map)).collect();
    let steps = block.steps.iter().map(|step| Step { after: step.after.map(&map), lazy: step.lazy.map(|lazy| lazy.map(&map)), ..*step }).collect();
    Block { start: block.start, end: block.end, nodes, effects, steps, stop: block.stop }
}

/// 既に確保した作用と statepoint の値を番号表で置き換える。
fn remap_refs<M: Isa>(block: &mut Block<M>, map: &[Value]) {
    for effect in &mut block.effects {
        *effect = effect.map(|value| mapped(map, value));
    }
    for step in &mut block.steps {
        step.after = step.after.map(|value| mapped(map, value));
        step.lazy = step.lazy.map(|lazy| lazy.map(|value| mapped(map, value)));
    }
}

/// 作用と statepoint から辿れない値を除く。
fn sweep<M: Isa>(mut block: Block<M>, mut map: Vec<Value>) -> Block<M> {
    let mut live = alloc::vec![false; block.nodes.len()];
    for root in block.roots() {
        if let Some(slot) = live.get_mut(root.index()) {
            *slot = true;
        }
    }
    for at in (0..block.nodes.len()).rev() {
        if !live.get(at).copied().absent(Absent::PastEnd, false) {
            continue;
        }
        let operands = match block.nodes.get(at).copied() {
            Some(Node::Bin(_, a, b)) => [Some(a), Some(b), None],
            Some(Node::Un(_, a)) => [Some(a), None, None],
            Some(Node::Select(c, a, b) | Node::Wide(_, c, a, b)) => [Some(c), Some(a), Some(b)],
            Some(Node::Packed(op)) => op.operands(),
            Some(Node::Const(_) | Node::Input(_) | Node::Load(_)) | None => [None, None, None],
        };
        for operand in operands.into_iter().flatten() {
            if let Some(slot) = live.get_mut(operand.index()) {
                *slot = true;
            }
        }
    }
    // fold の番号表は役目を終えたので、同じ領域を新しい番号に使う。
    map.clear();
    map.reserve(block.nodes.len());
    let (mut at, mut next) = (0usize, 0u32);
    // fold が作った領域をそのまま詰める。残す値の番号を先に記録してから、その値の参照を直す。
    // 番号は前から順なので、参照先の新しい番号は必ず既に表にある。
    block.nodes.retain_mut(|node| {
        let keep = live.get(at).copied().absent(Absent::PastEnd, false);
        at = at.saturating_add(1);
        map.push(Value(next));
        if keep {
            *node = match *node {
                Node::Const(_) | Node::Input(_) | Node::Load(_) => *node,
                Node::Bin(op, a, b) => Node::Bin(op, mapped(&map, a), mapped(&map, b)),
                Node::Un(op, a) => Node::Un(op, mapped(&map, a)),
                Node::Select(c, a, b) => Node::Select(mapped(&map, c), mapped(&map, a), mapped(&map, b)),
                Node::Wide(op, hi, lo, divisor) => Node::Wide(op, mapped(&map, hi), mapped(&map, lo), mapped(&map, divisor)),
                Node::Packed(op) => Node::Packed(op.map(|value| mapped(&map, value))),
            };
            next = next.saturating_add(1);
        }
        keep
    });
    remap_refs(&mut block, &map);
    block
}
