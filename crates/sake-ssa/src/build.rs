//! 値を作る道具: 32 ビットの演算と、sake-cpu の alu と同じ式のフラグ。
//!
//! フラグの式は sake-cpu の [`sake_cpu::alu`] を一つずつ写したもので、持ち上げの差分試験
//! (参照実行器との比較) が同じ値になることを確かめる。

use alloc::vec::Vec;

use sake_cpu::alu::Cond;
use sake_cpu::{Flags, Part, Width};

use crate::ir::{Bin, Effect, Node, Value};

/// 作っている途中の値と作用。
#[derive(Debug, Default)]
pub(crate) struct Builder {
    pub(crate) nodes: Vec<Node>,
    pub(crate) effects: Vec<Effect>,
}

/// フラグのビットの位置。
const fn position(flag: u32) -> u32 {
    flag.trailing_zeros()
}

impl Builder {
    pub(crate) fn push(&mut self, node: Node) -> Value {
        let value = Value(u32::try_from(self.nodes.len()).unwrap_or(u32::MAX));
        self.nodes.push(node);
        value
    }

    pub(crate) fn c(&mut self, value: u32) -> Value {
        self.push(Node::Const(value))
    }

    pub(crate) fn bin(&mut self, op: Bin, a: Value, b: Value) -> Value {
        self.push(Node::Bin(op, a, b))
    }

    /// 定数との演算。
    pub(crate) fn bin_c(&mut self, op: Bin, a: Value, b: u32) -> Value {
        let b = self.c(b);
        self.bin(op, a, b)
    }

    pub(crate) fn select(&mut self, condition: Value, then: Value, otherwise: Value) -> Value {
        self.push(Node::Select(condition, then, otherwise))
    }

    /// 0 か 1 の値の否定。
    pub(crate) fn not1(&mut self, a: Value) -> Value {
        self.bin_c(Bin::Xor, a, 1)
    }

    /// ビット `at` (0 か 1)。
    pub(crate) fn bit(&mut self, a: Value, at: u32) -> Value {
        let shifted = self.bin_c(Bin::Shr, a, at);
        self.bin_c(Bin::And, shifted, 1)
    }

    /// EFLAGS のビット `flag` (0 か 1)。
    pub(crate) fn flag(&mut self, flags: Value, flag: u32) -> Value {
        self.bit(flags, position(flag))
    }

    /// 幅の最上位ビット (0 か 1)。
    pub(crate) fn msb(&mut self, width: Width, a: Value) -> Value {
        self.bit(a, width.bits().saturating_sub(1))
    }

    /// 幅 `width` の値を 32 ビットへ符号拡張する。
    pub(crate) fn sign_extend(&mut self, width: Width, a: Value) -> Value {
        let by = 32u32.saturating_sub(width.bits());
        let up = self.bin_c(Bin::Shl, a, by);
        self.bin_c(Bin::Sar, up, by)
    }

    /// `(old & !mask) | (value & mask)`。
    pub(crate) fn with(&mut self, old: Value, mask: u32, value: Value) -> Value {
        let kept = self.bin_c(Bin::And, old, !mask);
        let new = self.bin_c(Bin::And, value, mask);
        self.bin(Bin::Or, kept, new)
    }

    /// レジスタの一部 (上位は 0)。
    pub(crate) fn extract(&mut self, reg: Value, part: Part) -> Value {
        match part {
            Part::Low8 => self.bin_c(Bin::And, reg, 0xFF),
            Part::High8 => self.bit_field(reg, 8, 0xFF),
            Part::Low16 => self.bin_c(Bin::And, reg, 0xFFFF),
            Part::Full => reg,
        }
    }

    fn bit_field(&mut self, a: Value, at: u32, mask: u32) -> Value {
        let shifted = self.bin_c(Bin::Shr, a, at);
        self.bin_c(Bin::And, shifted, mask)
    }

    /// レジスタの一部を書いた値。他の部分は変えない。
    pub(crate) fn insert(&mut self, reg: Value, part: Part, value: Value) -> Value {
        match part {
            Part::Low8 => self.with(reg, 0xFF, value),
            Part::High8 => {
                let low = self.bin_c(Bin::And, value, 0xFF);
                let moved = self.bin_c(Bin::Shl, low, 8);
                self.with(reg, 0xFF00, moved)
            }
            Part::Low16 => self.with(reg, 0xFFFF, value),
            Part::Full => value,
        }
    }

    /// 読み出しの作用と、その値。
    pub(crate) fn load(&mut self, width: Width, addr: Value) -> Value {
        let effect = u32::try_from(self.effects.len()).unwrap_or(u32::MAX);
        self.effects.push(Effect::Load { width, addr });
        self.push(Node::Load(effect))
    }

    /// 0 か 1 の値をビット `flag` へ置いた値。
    fn place(&mut self, one: Value, flag: u32) -> Value {
        self.bin_c(Bin::Shl, one, position(flag))
    }

    /// 0 か 1 の値の組から、フラグのビットの値を作る。
    fn compose(&mut self, bits: &[(Value, u32)]) -> Value {
        let mut out = self.c(0);
        for (one, flag) in bits {
            let placed = self.place(*one, *flag);
            out = self.bin(Bin::Or, out, placed);
        }
        out
    }

    /// 結果 (幅の中) から決まる SF・ZF・PF。
    fn szp(&mut self, width: Width, result: Value) -> [(Value, u32); 3] {
        let sf = self.msb(width, result);
        let zero = self.c(0);
        let zf = self.bin(Bin::Eq, result, zero);
        let mut x = self.bin_c(Bin::And, result, 0xFF);
        for by in [4, 2, 1] {
            let shifted = self.bin_c(Bin::Shr, x, by);
            x = self.bin(Bin::Xor, x, shifted);
        }
        let odd = self.bin_c(Bin::And, x, 1);
        let pf = self.not1(odd);
        [(sf, Flags::SF), (zf, Flags::ZF), (pf, Flags::PF)]
    }

    /// `alu::add`: 結果と STATUS のフラグの値。`carry` は 0 か 1。
    pub(crate) fn add(&mut self, width: Width, a: Value, b: Value, carry: Value) -> (Value, Value) {
        let (a, b, r) = self.carried(Bin::Add, width, a, b, carry);
        // 繰り上がりは、結果が a より小さいか、a と等しくて carry が 1 のとき。
        let cf = self.below_or_same(r, a, carry);
        let ab = self.bin(Bin::Xor, a, b);
        let ar = self.bin(Bin::Xor, a, r);
        let br = self.bin(Bin::Xor, b, r);
        let both = self.bin(Bin::And, ar, br);
        self.arith_flags(width, r, cf, ab, both)
    }

    /// `alu::sub`: 結果と STATUS のフラグの値。`borrow` は 0 か 1。
    pub(crate) fn sub(&mut self, width: Width, a: Value, b: Value, borrow: Value) -> (Value, Value) {
        let (a, b, r) = self.carried(Bin::Sub, width, a, b, borrow);
        // 借りは a < b + borrow、すなわち a < b か、a = b で borrow が 1 のとき。
        let cf = self.below_or_same(a, b, borrow);
        let ab = self.bin(Bin::Xor, a, b);
        let ar = self.bin(Bin::Xor, a, r);
        let both = self.bin(Bin::And, ab, ar);
        self.arith_flags(width, r, cf, ab, both)
    }

    /// `width` に切った `a`・`b` と、`(a op b) op carry` を `width` に切った結果。
    fn carried(&mut self, op: Bin, width: Width, a: Value, b: Value, carry: Value) -> (Value, Value, Value) {
        let a = self.bin_c(Bin::And, a, width.mask());
        let b = self.bin_c(Bin::And, b, width.mask());
        let once = self.bin(op, a, b);
        let twice = self.bin(op, once, carry);
        (a, b, self.bin_c(Bin::And, twice, width.mask()))
    }

    /// `x < y`、または `x = y` で `carry` が 1 (足し算の繰り上がりと引き算の借り)。
    fn below_or_same(&mut self, x: Value, y: Value, carry: Value) -> Value {
        let below = self.bin(Bin::Ult, x, y);
        let same = self.bin(Bin::Eq, x, y);
        let same = self.bin(Bin::And, same, carry);
        self.bin(Bin::Or, below, same)
    }

    /// 足し算・引き算のフラグ: AF は `ab ^ r` の 4 ビット目、OF は `both` の最上位のビット。
    fn arith_flags(&mut self, width: Width, r: Value, cf: Value, ab: Value, both: Value) -> (Value, Value) {
        let abr = self.bin(Bin::Xor, ab, r);
        let af = self.bit(abr, 4);
        let of = self.msb(width, both);
        let [sf, zf, pf] = self.szp(width, r);
        let flags = self.compose(&[(cf, Flags::CF), pf, (af, Flags::AF), zf, sf, (of, Flags::OF)]);
        (r, flags)
    }

    /// `alu::logic`: 結果と STATUS のフラグの値 (CF・OF・AF は 0)。
    pub(crate) fn logic(&mut self, width: Width, result: Value) -> (Value, Value) {
        let r = self.bin_c(Bin::And, result, width.mask());
        let [sf, zf, pf] = self.szp(width, r);
        let flags = self.compose(&[pf, zf, sf]);
        (r, flags)
    }

    /// `alu::shift` の SHL・SHR・SAR (回数 `count` は 1 から 31。0 の場合は呼び出し側が選ぶ)。
    /// 結果と STATUS のフラグの値。
    pub(crate) fn shift(&mut self, op: Shift3, width: Width, a: Value, count: Value) -> (Value, Value) {
        let bits = self.c(width.bits());
        let less = self.bin_c(Bin::Sub, count, 1);
        let (r, cf, of) = match op {
            Shift3::Shl => {
                let shifted = self.bin(Bin::Shl, a, count);
                let r = self.bin_c(Bin::And, shifted, width.mask());
                // 押し出されたビットは a のビット (幅 - 回数)。回数が幅を超えれば 0。
                let at = self.bin(Bin::Sub, bits, count);
                let out = self.bin(Bin::Shr, a, at);
                let out = self.bin_c(Bin::And, out, 1);
                let beyond = self.bin(Bin::Ult, bits, count);
                let zero = self.c(0);
                let cf = self.select(beyond, zero, out);
                let top = self.msb(width, r);
                let of = self.bin(Bin::Xor, top, cf);
                (r, cf, of)
            }
            Shift3::Shr => {
                let out = self.bin(Bin::Shr, a, less);
                let cf = self.bin_c(Bin::And, out, 1);
                let r = self.bin(Bin::Shr, a, count);
                let of = self.msb(width, a);
                (r, cf, of)
            }
            Shift3::Sar => {
                let wide = self.sign_extend(width, a);
                let out = self.bin(Bin::Sar, wide, less);
                let cf = self.bin_c(Bin::And, out, 1);
                let shifted = self.bin(Bin::Sar, wide, count);
                let r = self.bin_c(Bin::And, shifted, width.mask());
                let of = self.c(0);
                (r, cf, of)
            }
        };
        let [sf, zf, pf] = self.szp(width, r);
        let flags = self.compose(&[(cf, Flags::CF), pf, zf, sf, (of, Flags::OF)]);
        (r, flags)
    }

    /// 条件 (0 か 1)。
    pub(crate) fn cond(&mut self, cond: Cond, flags: Value) -> Value {
        match cond {
            Cond::O => self.flag(flags, Flags::OF),
            Cond::No => self.flag_clear(flags, Flags::OF),
            Cond::B => self.flag(flags, Flags::CF),
            Cond::Ae => self.flag_clear(flags, Flags::CF),
            Cond::E => self.flag(flags, Flags::ZF),
            Cond::Ne => self.flag_clear(flags, Flags::ZF),
            Cond::S => self.flag(flags, Flags::SF),
            Cond::Ns => self.flag_clear(flags, Flags::SF),
            Cond::P => self.flag(flags, Flags::PF),
            Cond::Np => self.flag_clear(flags, Flags::PF),
            Cond::Be => self.below_or_equal(flags),
            Cond::A => {
                let be = self.below_or_equal(flags);
                self.not1(be)
            }
            Cond::L => self.less(flags),
            Cond::Ge => {
                let less = self.less(flags);
                self.not1(less)
            }
            Cond::Le => self.less_or_equal(flags),
            Cond::G => {
                let le = self.less_or_equal(flags);
                self.not1(le)
            }
        }
    }

    fn flag_clear(&mut self, flags: Value, flag: u32) -> Value {
        let one = self.flag(flags, flag);
        self.not1(one)
    }

    /// CF = 1 または ZF = 1。
    fn below_or_equal(&mut self, flags: Value) -> Value {
        let cf = self.flag(flags, Flags::CF);
        let zf = self.flag(flags, Flags::ZF);
        self.bin(Bin::Or, cf, zf)
    }

    /// SF ≠ OF。
    fn less(&mut self, flags: Value) -> Value {
        let sf = self.flag(flags, Flags::SF);
        let of = self.flag(flags, Flags::OF);
        self.bin(Bin::Xor, sf, of)
    }

    /// ZF = 1 または SF ≠ OF。
    fn less_or_equal(&mut self, flags: Value) -> Value {
        let zf = self.flag(flags, Flags::ZF);
        let less = self.less(flags);
        self.bin(Bin::Or, zf, less)
    }
}

/// 持ち上げるシフト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shift3 {
    Shl,
    Shr,
    Sar,
}
