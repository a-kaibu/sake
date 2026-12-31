//! 値を一つずつ簡単にする表。

use alloc::vec::Vec;
use sake_num::{Absent, OrAbsent as _};
use crate::ir::vector::Folded;
use crate::ir::{Bin, Lanes, Node, Un, Value, Wide};
use crate::isa::{Entry, Word, amount};
use super::{Seen, Slot, top};

/// 新しい値の表を作る途中。
#[derive(Default)]
pub(super) struct Table<W, I, V> {
    pub(super) nodes: Vec<Node<W, I, V>>,
    // 値ごとの立てうるビット。既に作った節は不変なので一度だけ計算する。
    pub(super) reached: Vec<W>,
    pub(super) seen: Seen,
    // 0 と 1 は頻繁に現れるので、共有表を引かずに番号を覚える。
    pub(super) zero: Option<Value>,
    pub(super) one: Option<Value>,
    /// 値の番号が 32 ビットに収まらなくなった (畳み込みをやめ、ブロックを変えない)。
    pub(super) full: bool,
}

impl<W: Word, I: Entry, V: Lanes> Table<W, I, V> {
    /// 新しい表の値 `value` の定義。
    pub(super) fn node(&self, value: Value) -> Option<Node<W, I, V>> {
        self.nodes.get(value.index()).copied()
    }

    /// 定数の値。
    pub(super) fn constant(&self, value: Value) -> Option<W> {
        self.node(value)?.constant()
    }

    /// 32 ビットの定数 `k` を一語へ 0 で広げた値の番号。
    #[flux_rs::spec(fn(&mut Self, u32) -> Value)]
    pub(super) fn constant_value(&mut self, k: u32) -> Value {
        self.add(Node::Const(W::from(k)))
    }

    /// 値を足す (同じ値が既にあればそれを使う)。読み出しの値は作用ごとに一つなので共有しない。
    pub(super) fn add(&mut self, node: Node<W, I, V>) -> Value {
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
    pub(super) fn bin(&mut self, op: Bin, a: Value, b: Value) -> Value {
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
        // `(x & j) | (x & k)` は `x & (j | k)`: ビットごとに見れば同じ式。フラグの合成がこの形を作る
        // (CF を残す演算の前の値は `(前のフラグ & 決めないビット) | (由来の CF)` で、由来が同じフラグなら
        // 一つの `&` になる)。j・k は定数なので `j | k` は畳まれ、一つの `&` になる。
        if op == Bin::Or
            && let (Some(Node::Bin(Bin::And, x, j)), Some(Node::Bin(Bin::And, x2, k))) = (self.node(a), self.node(b))
            && x == x2
            && let (Some(jc), Some(kc)) = (self.constant(j), self.constant(k))
        {
            let merged = self.add(Node::Const(jc | kc));
            return self.bin(Bin::And, x, merged);
        }
        self.add(Node::Bin(op, a, b))
    }

    /// `a op k` (k は定数) が既にある値になるなら、その値。
    ///
    /// # 契約
    /// - 拒む: 恒等式の当てはまらない形なら `None`
    /// - 後: `a op k` (k は定数) と同じ値になる、既にあるか定数の値 @test(simplify_is_equivalent_on_random_blocks) @test(shifts_undone_by_a_right_shift_disappear_only_when_nothing_overflows)
    #[flux_rs::spec(fn(&mut Self, Bin, Value, W) -> Option<Value>)]
    pub(super) fn identity(&mut self, op: Bin, a: Value, k: W) -> Option<Value> {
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
    #[flux_rs::spec(fn(&mut Self, Value, W) -> Option<Value>)]
    pub(super) fn mask(&mut self, a: Value, k: W) -> Option<Value> {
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
    pub(super) fn unshift(&self, a: Value, c: u32) -> Option<Value> {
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
    #[flux_rs::spec(fn(&mut Self, Value, u32) -> Option<Value>)]
    pub(super) fn drop_shifted_out(&mut self, a: Value, c: u32) -> Option<Value> {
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
    pub(super) fn negated_sign(&mut self, b: Value) -> Option<Value> {
        let Node::Bin(Bin::Shr, x, by) = self.node(b)? else { return None };
        if !top(self.constant(by)?) {
            return None;
        }
        Some(self.bin(Bin::Sar, x, by))
    }

    /// 値が立てうるビット (分からなければ全ビット)。未知も全ビットの定数も同じ上からの見積もり。
    pub(super) fn reach(&self, a: Value) -> W {
        self.reached.get(a.index()).copied().absent(Absent::PastEnd, W::MAX)
    }

    /// 新しい節の事実は、先に確定したオペランドの事実だけから求める。
    pub(super) fn reach_of(&self, node: Node<W, I, V>) -> W {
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
    pub(super) fn un(&mut self, op: Un, a: Value) -> Value {
        match self.constant(a) {
            Some(k) => self.add(Node::Const(op.apply(k))),
            None => self.add(Node::Un(op, a)),
        }
    }

    /// # 契約
    /// - 後: `hi:lo` を `divisor` で割る演算 `op` と同じ値の番号。全てが定数なら畳み、被除数が一語に収まり除数が定数なら掛け算とシフトにする @test(simplify_is_equivalent_on_random_blocks) @test(constant_divisions_become_multiplications)
    pub(super) fn wide(&mut self, op: Wide, hi: Value, lo: Value, divisor: Value) -> Value {
        match (self.constant(hi), self.constant(lo), self.constant(divisor)) {
            (Some(h), Some(l), Some(d)) => self.add(Node::Const(op.apply(h, l, d))),
            _unknown => self.divide_by_constant(op, hi, lo, divisor).absent_with(Absent::Declined, || self.add(Node::Wide(op, hi, lo, divisor))),
        }
    }

    /// 128 ビットの値の演算 `op` と同じ値の番号。
    pub(super) fn packed(&mut self, op: V) -> Value {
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
    pub(super) fn select(&mut self, c: Value, a: Value, b: Value) -> Value {
        if let Some(k) = self.constant(c) {
            return if k == W::from(0) { b } else { a };
        }
        if a == b {
            return a;
        }
        self.add(Node::Select(c, a, b))
    }
}
