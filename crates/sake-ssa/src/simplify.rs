//! 簡約: 定数の畳み込み、恒等式、共通部分式の共有、使われない値の除去。
//!
//! 作用 (数・順・種類・幅) と statepoint の数は変えない。値の順は保ち、置き換える値はどれも
//! 元の値と同じか早い時に決まるので、[`Block::well_formed`] の約束も保つ。変換の前後の同値は
//! 試験が SMT のソルバで確かめる ([`crate::smt`])。

use alloc::vec::Vec;
use core::hash::{Hash, Hasher};

use crate::ir::{Bin, Block, Effect, Float, Node, Step, Un, Value, Wide};

mod divide;
#[cfg(test)]
mod tests;

pub use self::divide::{UnsignedMagic, signed_magic, unsigned_magic};

/// 簡約したブロック。約束の成り立たないブロックは、そのまま返す。
///
/// # 契約
/// - 後: 定数の畳み込み・恒等式・共通部分式の共有・使われない値の除去をしたブロック。作用 (数・順・種類・幅) と statepoint の数は変えず、約束 (Block::well_formed) を保ち、どの入口の状態とメモリでも元と同じ値になる。約束の成り立たないブロックはそのまま @test(simplify_is_equivalent_on_random_blocks) @test(simplify_is_equivalent_on_guest_code) @test(lifted_blocks_and_their_rewrites_match_the_reference)
#[must_use]
pub fn simplify(block: &Block) -> Block {
    if !block.well_formed() {
        return block.clone();
    }
    let Some(folded) = fold(block) else { return block.clone() };
    sweep(folded)
}

/// 新しい値の表を作る途中。
#[derive(Default)]
struct Table {
    nodes: Vec<Node>,
    seen: Seen,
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
enum Entry {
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
    #[flux_rs::spec(fn(&Self) -> u64)]
    fn finish(&self) -> u64 {
        self.0
    }
}

impl Seen {
    /// `count` 個の値を、欄を増やさずに覚えられる空の索引 (欄の数は 2 の冪で、`count` の倍以上)。
    ///
    /// # 契約
    /// - 後: `count` 個の値を欄を増やさずに覚えられる空の索引 (欄の数は 2 の冪で、`count` の倍より多く、64 以上)
    ///
    /// 篩型で絞らない: 個数はどの値でも (saturating の算術で大きさを決める)
    #[flux_rs::spec(fn(usize) -> Seen)]
    fn with_room(count: usize) -> Seen {
        let size = count.saturating_mul(2).saturating_add(1).checked_next_power_of_two().unwrap_or(64).max(64);
        Seen { slots: alloc::vec![0; size], len: 0 }
    }

    /// `node` の欄の番号の始まり (欄の数 `mask + 1` は 2 の冪)。
    ///
    /// # 契約
    /// - 後: `node` のハッシュの上位 32 ビットを `mask` で切った欄の番号 (`mask` 以下)
    ///
    /// 篩型で絞らない: `x & mask <= mask` はビットごとの演算の性質で、Flux はビット演算の範囲を追えない (docs/flux.md)
    #[flux_rs::spec(fn(Node, usize) -> usize)]
    fn start(node: Node, mask: usize) -> usize {
        let mut mix = Mix::default();
        node.hash(&mut mix);
        // 上のビットほどよく混ざる。
        let [a, b, c, d, ..] = mix.finish().to_be_bytes();
        crate::ir::position(u32::from_be_bytes([a, b, c, d])) & mask
    }

    /// `nodes` の中で `node` と同じ値か、新しい値を置く空き欄。
    ///
    /// # 契約
    /// - 前: 欄の数は 2 の冪で、空きの欄がある (insert が半分を越える前に増やす) @caller
    /// - 拒む: 未確保の表なら `None`
    /// - 後: `node` と同じ値があれば `Entry::Occupied` でその番号、無ければ `Entry::Vacant` で探索が止まった空き欄
    ///
    /// 篩型で絞らない: 欄の約束 (2 の冪・空きあり) は呼ぶ側の文書。値の番号は表の成長で変わる関係で、一つの値の篩型には書けない
    #[flux_rs::spec(fn(&Self, &[Node], Node) -> Option<Entry>)]
    fn entry(&self, nodes: &[Node], node: Node) -> Option<Entry> {
        let mask = self.slots.len().checked_sub(1)?;
        let mut at = Seen::start(node, mask);
        loop {
            let slot = *self.slots.get(at)?;
            let Some(index) = slot.checked_sub(1) else { return Some(Entry::Vacant(at)) };
            let value = Value(index);
            if nodes.get(value.index()) == Some(&node) {
                return Some(Entry::Occupied(value));
            }
            at = at.wrapping_add(1) & mask;
        }
    }

    /// 値 `value` (`nodes` の中の `node`) を覚える。`entry` で無いと分かった後に呼ぶ。成長すると
    /// 欄の位置が変わるので、その場合だけ `vacant` を捨てて探し直す。
    ///
    /// # 契約
    /// - 前: `node` は entry で無いと分かった値で、`value` は `nodes` の中の `node` の番号、`vacant` はその entry が返した空き欄 @caller
    /// - 後: 値 `value` を覚える。欄が半分以上埋まっていたら先に倍にして探し直す
    /// - 変える: self.len, self.slots
    ///
    /// 篩型で絞らない: 空き欄の位置は entry が返したものという約束は呼ぶ側の文書
    #[flux_rs::spec(fn(&mut Self, &[Node], Node, Value, Option<usize>))]
    fn insert(&mut self, nodes: &[Node], node: Node, value: Value, vacant: Option<usize>) {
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

    /// # 契約
    /// - 前: 空きの欄がある @caller
    /// - 後: `node` の始まりの欄から順に見た最初の空きの欄に `value` の番号 + 1 を入れる。欄が無ければ何もしない
    /// - 変える: self.slots
    fn place(&mut self, node: Node, value: Value) {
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
    ///
    /// # 契約
    /// - 後: 欄の数を倍 (64 以上) にし、覚えた値を全て入れ直す
    /// - 変える: self.slots
    ///
    /// 篩型で絞らない: 欄の並びはどの長さでも (値の番号の範囲は insert が確かめる)
    #[flux_rs::spec(fn(&mut Self, &[Node]))]
    fn grow(&mut self, nodes: &[Node]) {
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

impl Table {
    /// # 契約
    /// - 拒む: 値の番号が表の外なら `None`
    /// - 後: 新しい表の値 `value` の定義
    fn node(&self, value: Value) -> Option<Node> {
        self.nodes.get(value.index()).copied()
    }

    /// # 契約
    /// - 拒む: 値が定数でないか表の外なら `None`
    /// - 後: 定数の値
    ///
    /// 篩型で絞らない: 定数はどの値でも
    #[flux_rs::spec(fn(&Self, Value) -> Option<u32>)]
    fn constant(&self, value: Value) -> Option<u32> {
        match self.node(value)? {
            Node::Const(k) => Some(k),
            Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..) => None,
        }
    }

    /// 値を足す (同じ値が既にあればそれを使う)。読み出しの値は作用ごとに一つなので共有しない。
    ///
    /// # 契約
    /// - 後: `node` の値の番号。読み出しでない同じ値が既にあればそれを使い、無ければ末尾に足して覚える。新しい番号が 32 ビットに収まらなければ `full` を立て、最後の番号を返す (畳み込みをやめる)
    /// - 変える: self.full, self.nodes, self.seen
    fn add(&mut self, node: Node) -> Value {
        let Some(value) = Value::at(self.nodes.len()) else {
            self.full = true;
            return Value(u32::MAX);
        };
        if matches!(node, Node::Load(_)) {
            self.nodes.push(node);
            return value;
        }
        let vacant = match self.seen.entry(&self.nodes, node) {
            Some(Entry::Occupied(found)) => return found,
            Some(Entry::Vacant(at)) => Some(at),
            None => None,
        };
        self.nodes.push(node);
        self.seen.insert(&self.nodes, node, value, vacant);
        value
    }

    /// 二項演算を簡約して足す。
    ///
    /// # 契約
    /// - 後: `a op b` と同じ値の番号。両方が定数なら畳み、恒等式と同じ相手の式で簡約し、可換なら定数を右へ寄せる
    /// - 変える: self.full, self.nodes, self.seen
    fn bin(&mut self, op: Bin, a: Value, b: Value) -> Value {
        // 定数を右へ寄せる (共有と恒等式のため)。
        let (a, b) = if op.commutes() && self.constant(a).is_some() && self.constant(b).is_none() { (b, a) } else { (a, b) };
        if op == Bin::Sub
            && self.constant(a) == Some(0)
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
                Bin::Sub | Bin::Xor | Bin::Ult | Bin::Slt => return self.add(Node::Const(0)),
                Bin::Eq => return self.add(Node::Const(1)),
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
    #[flux_rs::spec(fn(&mut Self, Bin, Value, u32) -> Option<Value>)]
    fn identity(&mut self, op: Bin, a: Value, k: u32) -> Option<Value> {
        match (op, k) {
            (Bin::Add | Bin::Sub | Bin::Or | Bin::Xor, 0) | (Bin::And, u32::MAX) | (Bin::Mul, 1) => Some(a),
            (Bin::Shl | Bin::Shr | Bin::Sar, k) if k % 32 == 0 => Some(a),
            (Bin::And | Bin::Ult | Bin::Mul | Bin::MulHigh | Bin::MulHighU, 0) => Some(self.add(Node::Const(0))),
            (Bin::Or, u32::MAX) => Some(self.add(Node::Const(u32::MAX))),
            (Bin::And, k) => self.mask(a, k),
            (Bin::Shr, k) => self.unshift(a, k % 32).or_else(|| self.drop_shifted_out(a, k % 32)),
            _other => None,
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
    #[flux_rs::spec(fn(&mut Self, Value, u32) -> Option<Value>)]
    fn mask(&mut self, a: Value, k: u32) -> Option<Value> {
        if let Some(reach) = self.reach(a) {
            if reach & !k == 0 {
                return Some(a);
            }
            if reach & k == 0 {
                return Some(self.add(Node::Const(0)));
            }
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
            // `(x >> c) & k` は `x` の `k << c` のビットだけを見る (`k` の上の方は 32 ビットの外から来る 0 なので落としてよい)。
            // `x & (k << c)` が簡約できたときだけ、その値をずらし直す。
            Some(Node::Bin(Bin::Shr, x, by)) => {
                let c = self.constant(by)? % 32;
                let narrowed = self.mask(x, k.wrapping_shl(c))?;
                if narrowed == x {
                    return None;
                }
                let shifted = self.bin(Bin::Shr, narrowed, by);
                let kv = self.add(Node::Const(k));
                Some(self.bin(Bin::And, shifted, kv))
            }
            Some(Node::Const(_) | Node::Un(..) | Node::Input(_) | Node::Load(_) | Node::Select(..) | Node::Bin(..) | Node::Wide(..)) | None => None,
        }
    }

    /// `a >> c`: `a` が `y << c` で、`y` の立てうるビットが左へ `c` ずらしても溢れないなら `y`。
    ///
    /// # 契約
    /// - 拒む: `a` が同じ量の左シフトでないか、`y` の立てうるビットが分からないか溢れるなら `None`
    /// - 後: `a >> c` と同じ値 `y` @test(shifts_undone_by_a_right_shift_disappear_only_when_nothing_overflows)
    ///
    /// 篩型で絞らない: ずらす量はどの値でも (32 で割った余りと比べる)
    #[flux_rs::spec(fn(&Self, Value, u32) -> Option<Value>)]
    fn unshift(&self, a: Value, c: u32) -> Option<Value> {
        let Some(Node::Bin(Bin::Shl, y, by)) = self.node(a) else { return None };
        if self.constant(by)? % 32 != c || self.reach(y)?.leading_zeros() < c {
            return None;
        }
        Some(y)
    }

    /// `a >> c`: 右へ落ちる下位 `c` ビットを `a` から取り除けるなら、取り除いた値の `>> c`。
    ///
    /// # 契約
    /// - 前: `c < 32` @flux
    /// - 拒む: `a & (!0 << c)` が `a` より簡単にならないなら `None`
    /// - 後: `a >> c` と同じ値 @test(shifts_undone_by_a_right_shift_disappear_only_when_nothing_overflows)
    /// - 変える: self.full, self.nodes, self.seen
    #[flux_rs::spec(fn(&mut Self, Value, c: u32{c < 32}) -> Option<Value>)]
    fn drop_shifted_out(&mut self, a: Value, c: u32) -> Option<Value> {
        let narrowed = self.mask(a, u32::MAX.wrapping_shl(c))?;
        if narrowed == a {
            return None;
        }
        let by = self.add(Node::Const(c));
        Some(self.bin(Bin::Shr, narrowed, by))
    }

    /// `0 - (x >> 31)` (論理シフトで取り出した符号のビットの符号を反す。CDQ の EDX) は `x` の 31 の算術シフト。
    ///
    /// # 契約
    /// - 拒む: `b` が 31 (32 で割った余り) の論理シフトでなければ `None`
    /// - 後: `0 - b` と同じ値: `b` が `x >> 31` (論理シフト) なら `x` を 31 だけ算術シフトした値 @test(a_negated_sign_bit_is_an_arithmetic_shift)
    /// - 変える: self.full, self.nodes, self.seen
    fn negated_sign(&mut self, b: Value) -> Option<Value> {
        let Node::Bin(Bin::Shr, x, by) = self.node(b)? else { return None };
        if self.constant(by)? % 32 != 31 {
            return None;
        }
        Some(self.bin(Bin::Sar, x, by))
    }

    /// 値が立てうるビット (分からなければ `None`)。
    ///
    /// # 契約
    /// - 拒む: 分からなければ `None`
    /// - 後: 値 `a` が立てうるビット (定数はその値、定数との積はその定数、比較と商の溢れは 1、0 のビットの数は 0x3F、`|`・`^` と選びは両方の和、定数での論理シフトはシフトしたビット (シフトする値が分からなければ全てのビットをシフトしたもの))
    ///
    /// 篩型で絞らない: 立てうるビットは形ごとの見積もりで、どの並びもありうる
    #[flux_rs::spec(fn(&Self, Value) -> Option<u32>)]
    fn reach(&self, a: Value) -> Option<u32> {
        match self.node(a)? {
            Node::Const(k) => Some(k),
            Node::Bin(Bin::And, x, y) => match (self.constant(x), self.constant(y)) {
                (Some(k), _) | (_, Some(k)) => Some(k),
                (None, None) => None,
            },
            Node::Bin(Bin::Eq | Bin::Ult | Bin::Slt, _, _) | Node::Wide(Wide::OverU | Wide::OverS, ..) => Some(1),
            // 0 のビットの数は 0 から 32。
            Node::Un(..) => Some(0x3F),
            Node::Bin(Bin::Or | Bin::Xor, x, y) | Node::Select(_, x, y) => Some(self.reach(x)? | self.reach(y)?),
            // シフトの量は 32 で割った余り (Wasm と同じ)。
            Node::Bin(Bin::Shl, x, by) => Some(self.reach(x).unwrap_or(u32::MAX).wrapping_shl(self.constant(by)?)),
            Node::Bin(Bin::Shr, x, by) => Some(self.reach(x).unwrap_or(u32::MAX).wrapping_shr(self.constant(by)?)),
            Node::Input(_) | Node::Load(_) | Node::Bin(Bin::Add | Bin::Sub | Bin::Sar | Bin::Mul | Bin::MulHigh | Bin::MulHighU, _, _) | Node::Wide(Wide::DivU | Wide::RemU | Wide::DivS | Wide::RemS, ..) => None,
        }
    }

    /// # 契約
    /// - 後: `op a` と同じ値の番号。`a` が定数なら畳む
    /// - 変える: self.full, self.nodes, self.seen
    fn un(&mut self, op: Un, a: Value) -> Value {
        match self.constant(a) {
            Some(k) => self.add(Node::Const(op.apply(k))),
            None => self.add(Node::Un(op, a)),
        }
    }

    /// # 契約
    /// - 後: `hi:lo` を `divisor` で割る演算 `op` と同じ値の番号。全てが定数なら畳み、被除数が 32 ビットに収まり除数が定数なら掛け算とシフトにする @test(simplify_is_equivalent_on_random_blocks) @test(constant_divisions_become_multiplications)
    /// - 変える: self.full, self.nodes, self.seen
    fn wide(&mut self, op: Wide, hi: Value, lo: Value, divisor: Value) -> Value {
        match (self.constant(hi), self.constant(lo), self.constant(divisor)) {
            (Some(h), Some(l), Some(d)) => self.add(Node::Const(op.apply(h, l, d))),
            _unknown => match self.divide_by_constant(op, hi, lo, divisor) {
                Some(value) => value,
                None => self.add(Node::Wide(op, hi, lo, divisor)),
            },
        }
    }

    /// # 契約
    /// - 後: `c` で選ぶ値と同じ値の番号。`c` が定数か両方が同じならその値
    /// - 変える: self.full, self.nodes, self.seen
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

/// 既に処理した値の新しい番号。
///
/// # 契約
/// - 後: `map` にあれば `value` の新しい番号、無ければ `value` のまま
///
/// 篩型で絞らない: 写像はどの長さでも (届かなければ元の値のまま)
#[flux_rs::spec(fn(&[Value], Value) -> Value)]
fn mapped(map: &[Value], value: Value) -> Value {
    map.get(value.index()).copied().unwrap_or(value)
}

/// 前から一度だけ見て、畳み込み・恒等式・共有を行う。
///
/// # 契約
/// - 前: `block` の約束が成り立つ @caller
/// - 拒む: 値の番号が 32 ビットに収まらなくなれば `None` (ブロックを変えない)
/// - 後: 前から一度だけ見て、畳み込み・恒等式・共有をしたブロック (値の順は保つ)
fn fold(block: &Block) -> Option<Block> {
    let mut table = Table { nodes: Vec::with_capacity(block.nodes.len()), seen: Seen::with_room(block.nodes.len()), full: false };
    let mut map: Vec<Value> = Vec::with_capacity(block.nodes.len());
    for node in &block.nodes {
        let value = match *node {
            Node::Const(_) | Node::Input(_) | Node::Load(_) => table.add(*node),
            Node::Bin(op, a, b) => table.bin(op, mapped(&map, a), mapped(&map, b)),
            Node::Un(op, a) => table.un(op, mapped(&map, a)),
            Node::Select(c, a, b) => table.select(mapped(&map, c), mapped(&map, a), mapped(&map, b)),
            Node::Wide(op, hi, lo, divisor) => table.wide(op, mapped(&map, hi), mapped(&map, lo), mapped(&map, divisor)),
        };
        map.push(value);
    }
    if table.full {
        return None;
    }
    // 共有の索引はもう引かない。作用と statepoint の新しい列を確保する前にその分を返す。
    drop(table.seen);
    Some(rebuild(block, table.nodes, |value| mapped(&map, value)))
}

/// 作用と statepoint の値を `map` で置き換えたブロック。
///
/// # 契約
/// - 後: 値を `nodes` にし、作用と statepoint の値を `map` で置き換えたブロック
fn rebuild(block: &Block, nodes: Vec<Node>, map: impl Fn(Value) -> Value) -> Block {
    let effects = block.effects.iter().map(|effect| remap_effect(*effect, &map)).collect();
    let steps = block.steps.iter().map(|step| Step { after: step.after.map(&map), lazy: step.lazy.map(|lazy| lazy.map(&map)), ..*step }).collect();
    Block { start: block.start, end: block.end, nodes, effects, steps, stop: block.stop }
}

/// 作用の値を `map` で置き換えた作用。
///
/// # 契約
/// - 後: 幅と種類を保ち、番地と値を `map` で置き換えた作用
fn remap_effect(effect: Effect, map: impl Fn(Value) -> Value) -> Effect {
    match effect {
        Effect::Load { width, addr } => Effect::Load { width, addr: map(addr) },
        Effect::Store { width, addr, value } => Effect::Store { width, addr: map(addr), value: map(value) },
        Effect::LoadWide { addr, span } => Effect::LoadWide { addr: map(addr), span },
        Effect::LoadLane { of, lane } => Effect::LoadLane { of, lane },
        Effect::StoreWide { addr, chunk } => Effect::StoreWide { addr: map(addr), chunk: chunk.map(&map) },
        Effect::Trap { when, trap } => Effect::Trap { when: map(when), trap },
        Effect::XmmLoad { xmm, lane } => Effect::XmmLoad { xmm, lane },
        Effect::XmmStore { xmm, lane, value } => Effect::XmmStore { xmm, lane, value: map(value) },
        Effect::Float(Float::Scalar { op, size, dst, low, high }) => Effect::Float(Float::Scalar { op, size, dst, low: map(low), high: map(high) }),
        Effect::Mxcsr => Effect::Mxcsr,
        Effect::Float(Float::FromInts { dst, values }) => Effect::Float(Float::FromInts { dst, values: values.map(map) }),
        Effect::Float(Float::FromInt { size, dst, value }) => Effect::Float(Float::FromInt { size, dst, value: map(value) }),
        Effect::Float(Float::ToInt { size, truncate, low, high }) => Effect::Float(Float::ToInt { size, truncate, low: map(low), high: map(high) }),
        Effect::Float(Float::CompareFlags { size, signaling, a, low, high }) => Effect::Float(Float::CompareFlags { size, signaling, a, low: map(low), high: map(high) }),
        Effect::Float(Float::Resize { from, dst, low, high }) => Effect::Float(Float::Resize { from, dst, low: map(low), high: map(high) }),
        Effect::Float(Float::Vector { op, dst, src }) => Effect::Float(Float::Vector { op, dst, src: src.map(map) }),
        Effect::Float(Float::Shift { op, lane, dst, count }) => Effect::Float(Float::Shift { op, lane, dst, count: count.map(map) }),
        Effect::Float(Float::Packed { op, size, dst, src }) => Effect::Float(Float::Packed { op, size, dst, src: src.map(map) }),
        Effect::X87Wait => Effect::X87Wait,
        Effect::X87(step) => Effect::X87(step.map(map)),
    }
}

/// 作用と statepoint から辿れない値を除く。
///
/// # 契約
/// - 後: 作用と statepoint から辿れない値を除き、番号を詰めたブロック
fn sweep(mut block: Block) -> Block {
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
            Some(Node::Un(_, a)) => [Some(a), None, None],
            Some(Node::Select(c, a, b) | Node::Wide(_, c, a, b)) => [Some(c), Some(a), Some(b)],
            Some(Node::Const(_) | Node::Input(_) | Node::Load(_)) | None => [None, None, None],
        };
        for operand in operands.into_iter().flatten() {
            if let Some(slot) = live.get_mut(operand.index()) {
                *slot = true;
            }
        }
    }
    let mut map: Vec<Value> = Vec::with_capacity(block.nodes.len());
    let (mut at, mut next) = (0usize, 0u32);
    // fold が作った領域をそのまま詰める。残す値の番号を先に記録してから、その値の参照を直す。
    // 番号は前から順なので、参照先の新しい番号は必ず既に表にある。
    block.nodes.retain_mut(|node| {
        let keep = live.get(at).copied().unwrap_or(false);
        at = at.saturating_add(1);
        map.push(Value(next));
        if keep {
            *node = match *node {
                Node::Const(_) | Node::Input(_) | Node::Load(_) => *node,
                Node::Bin(op, a, b) => Node::Bin(op, mapped(&map, a), mapped(&map, b)),
                Node::Un(op, a) => Node::Un(op, mapped(&map, a)),
                Node::Select(c, a, b) => Node::Select(mapped(&map, c), mapped(&map, a), mapped(&map, b)),
                Node::Wide(op, hi, lo, divisor) => Node::Wide(op, mapped(&map, hi), mapped(&map, lo), mapped(&map, divisor)),
            };
            next = next.saturating_add(1);
        }
        keep
    });
    for effect in &mut block.effects {
        *effect = remap_effect(*effect, |value| mapped(&map, value));
    }
    for step in &mut block.steps {
        step.after = step.after.map(|value| mapped(&map, value));
        step.lazy = step.lazy.map(|lazy| lazy.map(|value| mapped(&map, value)));
    }
    block
}
