//! 条件フラグの値の作り方: 四つの 0 か 1 の値と、システムレジスタ NZCV の形の値と、遅延した形。
//!
//! 式は sake-arm64 の [`sake_arm64::alu`] と同じ意味で、差分試験が確かめる。比較の後の条件は、フラグを作らずに二つの引数を直に
//! 比べる。

use sake_arm64::inst::Cond;
use sake_arm64::{Nzcv, Size};

use crate::build::{Breadth, Builder};
use crate::ir::{Bin, Lazy, LazyKind, Value};

use super::{Arm64, LazyNzcv};

/// 四つのフラグの、それぞれ 0 か 1 の値。
#[derive(Clone, Copy, Debug)]
pub(super) struct Bits {
    n: Value,
    z: Value,
    c: Value,
    v: Value,
}

/// 命令の後の条件フラグ。
#[derive(Clone, Copy, Debug)]
pub(super) struct Flags {
    /// 入口の条件フラグ。
    entry: Value,
    /// システムレジスタ NZCV の形の値。
    pub(super) value: Value,
    /// 四つに分けた値 (分けて作ったとき)。
    bits: Option<Bits>,
    /// 遅延した形で表せるなら、その形。
    pub(super) lazy: Option<Lazy<LazyNzcv>>,
}

impl Flags {
    /// 入口の条件フラグ `entry`。
    ///
    /// # 契約
    /// - 後: 値が `entry` の条件フラグ
    pub(super) const fn new(entry: Value) -> Flags {
        Flags { entry, value: entry, bits: None, lazy: None }
    }

    /// システムレジスタ NZCV へ `value` を書いた後のフラグ。
    ///
    /// # 契約
    /// - 後: `value` のビット 31 から 28 のフラグ
    /// - 変える: self, b
    pub(super) fn write(&mut self, b: &mut Builder<Arm64>, value: Value) {
        let value = b.bin_n(Bin::And, value, super::NZCV);
        *self = Flags { entry: self.entry, value, bits: None, lazy: None };
    }

    /// 四つの値 `bits` のフラグにする。
    ///
    /// # 契約
    /// - 後: 四つの値のフラグと、同じ値を表す遅延した形 `lazy`
    /// - 変える: self, b
    fn put(&mut self, b: &mut Builder<Arm64>, bits: Bits, lazy: Option<(LazyKind, Size, Value, Value)>) {
        let mut value = b.c(0);
        for (one, at) in [(bits.n, 31), (bits.z, 30), (bits.c, 29), (bits.v, 28)] {
            let placed = b.bin_n(Bin::Shl, one, at);
            value = b.bin(Bin::Or, value, placed);
        }
        let entry = self.entry;
        // どの演算も四つのフラグを全て決め、他のビットはいつも 0 なので、前のフラグは入口のものでよい。
        let lazy = lazy.map(|(kind, size, a, b)| Lazy { op: LazyNzcv { kind, size }, a, b, prior: entry });
        *self = Flags { entry, value, bits: Some(bits), lazy };
    }

    /// 四つの 0 か 1 の値。
    ///
    /// # 契約
    /// - 後: 今のフラグの N・Z・C・V (0 か 1)
    /// - 変える: b
    pub(super) fn bits(&self, b: &mut Builder<Arm64>) -> Bits {
        self.bits.unwrap_or_else(|| Bits { n: b.bit(self.value, 31), z: b.bit(self.value, 30), c: b.bit(self.value, 29), v: b.bit(self.value, 28) })
    }

    /// 今の C (0 か 1)。
    ///
    /// # 契約
    /// - 後: 今の C
    /// - 変える: b
    pub(super) fn carry(&self, b: &mut Builder<Arm64>) -> Value {
        self.bits(b).c
    }

    /// `a + b` (`a`・`y` は幅の中の値) のフラグにし、和を返す。
    ///
    /// # 契約
    /// - 後: `alu::add_with_carry(size, x, y, false)` の和とフラグ
    /// - 変える: self, b
    pub(super) fn add(&mut self, b: &mut Builder<Arm64>, size: Size, x: Value, y: Value) -> Value {
        let zero = b.c(0);
        self.add_carry(b, size, x, y, zero, Some((LazyKind::Add, size, x, y)))
    }

    /// `x + y + carry` のフラグにし、和を返す。
    ///
    /// # 契約
    /// - 前: `x`・`y` は幅の中の値、`carry` は 0 か 1、`lazy` は同じフラグを表す形 @caller
    /// - 後: `alu::add_with_carry` の和とフラグ
    /// - 変える: self, b
    pub(super) fn add_carry(&mut self, b: &mut Builder<Arm64>, size: Size, x: Value, y: Value, carry: Value, lazy: Option<(LazyKind, Size, Value, Value)>) -> Value {
        let sum = b.bin(Bin::Add, x, y);
        let sum = b.bin(Bin::Add, sum, carry);
        let r = b.bin_c(Bin::And, sum, size.cover());
        // 桁上がりは、結果が x より小さいか、x と等しくて carry が 1 のとき。
        let c = b.below_or_same(r, x, carry);
        let (xr, yr) = (b.bin(Bin::Xor, x, r), b.bin(Bin::Xor, y, r));
        let both = b.bin(Bin::And, xr, yr);
        self.finish(b, size, r, c, both, lazy);
        r
    }

    /// `x - y` (`x`・`y` は幅の中の値) のフラグにし、差を返す。
    ///
    /// # 契約
    /// - 後: `alu::add_with_carry(size, x, !y, true)` の和とフラグ
    /// - 変える: self, b
    pub(super) fn sub(&mut self, b: &mut Builder<Arm64>, size: Size, x: Value, y: Value) -> Value {
        let r = b.bin(Bin::Sub, x, y);
        let r = b.bin_c(Bin::And, r, size.cover());
        let borrow = b.bin(Bin::Ult, x, y);
        let c = b.not1(borrow);
        let (xy, xr) = (b.bin(Bin::Xor, x, y), b.bin(Bin::Xor, x, r));
        let both = b.bin(Bin::And, xy, xr);
        self.finish(b, size, r, c, both, Some((LazyKind::Sub, size, x, y)));
        r
    }

    /// 結果 `r` と C と、最上位のビットが V の値 `both` から、フラグを置く。
    ///
    /// # 契約
    /// - 後: N と Z は `r` から、C は `c`、V は `both` の最上位のビット
    /// - 変える: self, b
    fn finish(&mut self, b: &mut Builder<Arm64>, size: Size, r: Value, c: Value, both: Value, lazy: Option<(LazyKind, Size, Value, Value)>) {
        let bits = Bits { n: b.msb(size, r), z: b.bin_n(Bin::Eq, r, 0), c, v: b.msb(size, both) };
        self.put(b, bits, lazy);
    }

    /// ビットごとの演算の結果 `r` (幅の中の値) のフラグにする。
    ///
    /// # 契約
    /// - 後: `alu::logic_flags(size, r)`
    /// - 変える: self, b
    pub(super) fn logic(&mut self, b: &mut Builder<Arm64>, size: Size, r: Value) {
        let zero = b.c(0);
        self.finish(b, size, r, zero, zero, Some((LazyKind::Logic, size, r, zero)));
    }

    /// 順序のある浮動小数点の値を比べた答えを置く (FCMP)。
    ///
    /// # 契約
    /// - 前: `less` と `equal` は 0 か 1 @caller
    /// - 後: 小さければ N、等しければ Z と C、他は C だけが立つ
    /// - 変える: self, b
    pub(super) fn order(&mut self, b: &mut Builder<Arm64>, less: Value, equal: Value) {
        let (c, v) = (b.bin_c(Bin::Xor, less, 1), b.c(0));
        self.put(b, Bits { n: less, z: equal, c, v }, None);
    }

    /// 条件 `holds` が 0 なら、フラグを `otherwise` に置き換える (CCMP)。
    ///
    /// # 契約
    /// - 後: `holds` が 0 でなければ今のフラグ、0 なら `otherwise`
    /// - 変える: self, b
    pub(super) fn unless(&mut self, b: &mut Builder<Arm64>, holds: Value, otherwise: Nzcv) {
        let now = self.bits(b);
        let mut choose = |now: Value, other: bool| {
            let other = b.c(u64::from(other));
            b.select(holds, now, other)
        };
        let bits = Bits { n: choose(now.n, otherwise.n), z: choose(now.z, otherwise.z), c: choose(now.c, otherwise.c), v: choose(now.v, otherwise.v) };
        self.put(b, bits, None);
    }

    /// 条件 `cond` が成り立つか (0 か 1)。
    ///
    /// # 契約
    /// - 後: `alu::holds(cond, 今のフラグ)` @test(arm64_conditions_match_the_reference_for_every_flag_source)
    /// - 変える: b
    pub(super) fn holds(&self, b: &mut Builder<Arm64>, cond: Cond) -> Value {
        let (base, inverted) = match cond {
            Cond::Eq => (Cond::Eq, false),
            Cond::Ne => (Cond::Eq, true),
            Cond::Hs => (Cond::Hs, false),
            Cond::Lo => (Cond::Hs, true),
            Cond::Mi => (Cond::Mi, false),
            Cond::Pl => (Cond::Mi, true),
            Cond::Vs => (Cond::Vs, false),
            Cond::Vc => (Cond::Vs, true),
            Cond::Hi => (Cond::Hi, false),
            Cond::Ls => (Cond::Hi, true),
            Cond::Ge => (Cond::Ge, false),
            Cond::Lt => (Cond::Ge, true),
            Cond::Gt => (Cond::Gt, false),
            Cond::Le => (Cond::Gt, true),
            Cond::Always => return b.c(1),
        };
        let value = match self.compared(b, base) {
            Some(value) => value,
            None => self.of_bits(b, base),
        };
        if inverted { b.not1(value) } else { value }
    }

    /// 引き算の後の条件を、二つの引数の比較で表した値。
    ///
    /// # 契約
    /// - 拒む: フラグが引き算のものでないか、大小で表せない条件なら `None` (何も足さない)
    /// - 後: 条件が成り立つか (0 か 1)
    /// - 変える: b
    fn compared(&self, b: &mut Builder<Arm64>, cond: Cond) -> Option<Value> {
        let lazy = self.lazy.filter(|lazy| lazy.op.kind == LazyKind::Sub)?;
        let (x, y) = (lazy.a, lazy.b);
        let mut signed = |swap: bool| {
            let (x, y) = (b.sign_extend(lazy.op.size, x), b.sign_extend(lazy.op.size, y));
            if swap { b.bin(Bin::Slt, y, x) } else { b.bin(Bin::Slt, x, y) }
        };
        match cond {
            Cond::Ge => {
                let less = signed(false);
                Some(b.not1(less))
            }
            Cond::Gt => Some(signed(true)),
            Cond::Eq => Some(b.bin(Bin::Eq, x, y)),
            Cond::Hs => {
                let less = b.bin(Bin::Ult, x, y);
                Some(b.not1(less))
            }
            Cond::Hi => Some(b.bin(Bin::Ult, y, x)),
            Cond::Ne | Cond::Lo | Cond::Mi | Cond::Pl | Cond::Vs | Cond::Vc | Cond::Ls | Cond::Lt | Cond::Le | Cond::Always => None,
        }
    }

    /// 四つの値から作った、否定でない条件の値。
    ///
    /// # 契約
    /// - 前: `cond` は否定でない側の条件 @caller
    /// - 後: 条件が成り立つか (0 か 1)
    /// - 変える: b
    fn of_bits(&self, b: &mut Builder<Arm64>, cond: Cond) -> Value {
        let Bits { n, z, c, v } = self.bits(b);
        match cond {
            Cond::Eq | Cond::Ne => z,
            Cond::Hs | Cond::Lo => c,
            Cond::Mi | Cond::Pl => n,
            Cond::Vs | Cond::Vc => v,
            Cond::Hi | Cond::Ls => {
                let differs = b.not1(z);
                b.bin(Bin::And, c, differs)
            }
            Cond::Ge | Cond::Lt => b.bin(Bin::Eq, n, v),
            Cond::Gt | Cond::Le => {
                let least = b.bin(Bin::Eq, n, v);
                let differs = b.not1(z);
                b.bin(Bin::And, least, differs)
            }
            Cond::Always => b.c(1),
        }
    }
}
