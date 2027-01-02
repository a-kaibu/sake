//! 128 ビットの値の部品: 要素の並べ替え、形への切り詰め、要素ごとの演算、FPSR の飽和の印。
//!
//! 命令は V レジスタの値を丸ごと計算し、最後に形の外を 0 にする ([`ArmExec::cut_to`])。途中の値の形の外には何が入っていてもよい。
//! 飽和した要素があれば、FPSR の印の値に足す。印は状態の値なので、ブロックは飽和しても抜けない。

use sake_isa::{Sign, Fraction};
use sake_arm64::Vreg;
use sake_arm64::bits::ones;
use sake_arm64::fp::Status;
use sake_arm64::inst::{Lane, Shape};
use sake_cpu::inst::sse::{Lane as Width, Shift};

use sake_num::{Absent, OrAbsent as _};
use crate::ir::vector::{Packed, Short, Tiny, VectorBin, VectorUn};
use crate::ir::{Bin, Node, V128, Value};

use super::exec::ArmExec;

/// 飽和の印 (FPSR.QC) の位置。
const SATURATED: u32 = Status::SATURATED.register().trailing_zeros();

/// 要素の幅の、共通の名前。
pub(super) const fn width(lane: Lane) -> Width {
    match lane {
        Lane::B => Width::B,
        Lane::H => Width::W,
        Lane::S => Width::D,
        Lane::D => Width::Q,
    }
}

/// 64 ビットより狭い要素の幅。
pub(super) const fn short(lane: Lane) -> Option<Short> {
    match lane {
        Lane::B => Some(Short::B),
        Lane::H => Some(Short::W),
        Lane::S => Some(Short::D),
        Lane::D => None,
    }
}

/// 32 ビットより狭い要素の幅。
pub(super) const fn tiny(lane: Lane) -> Option<Tiny> {
    match lane {
        Lane::B => Some(Tiny::B),
        Lane::H => Some(Tiny::W),
        Lane::S | Lane::D => None,
    }
}

/// 要素のバイト数。
#[flux_rs::spec(fn(Lane) -> u8{v: v == 1 || v == 2 || v == 4 || v == 8})]
pub(super) const fn size(lane: Lane) -> u8 {
    match lane {
        Lane::B => 1,
        Lane::H => 2,
        Lane::S => 4,
        Lane::D => 8,
    }
}

/// 128 ビットに並ぶ要素の数。
#[flux_rs::spec(fn(Lane) -> u8{v: v == 2 || v == 4 || v == 8 || v == 16})]
pub(super) const fn full(lane: Lane) -> u8 {
    match lane {
        Lane::B => 16,
        Lane::H => 8,
        Lane::S => 4,
        Lane::D => 2,
    }
}

/// 要素の番号や数の、並べ替えの表での値。
pub(super) const fn small(value: u32) -> u8 {
    let [low, ..] = value.to_le_bytes();
    low
}

/// `lane` の要素ごとに、`from` の番号の要素を選ぶ並べ替えの表。番号は一つ目の値の要素から数え、二つ目の値の要素が続く。
fn order<F: Fn(u8) -> u8>(lane: Lane, from: F) -> [u8; 16] {
    let (bytes, mask) = (size(lane), full(lane).wrapping_mul(2).wrapping_sub(1));
    [0u8, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15].map(|at| {
        let (index, byte) = (at.checked_div(bytes).absent(Absent::DividedByZero, 0), at.checked_rem(bytes).absent(Absent::DividedByZero, 0));
        (from(index) & mask).wrapping_mul(bytes).wrapping_add(byte)
    })
}

/// 形の要素が並ぶビット数。
const fn extent(shape: Shape) -> u32 {
    shape.lane.bits().wrapping_mul(shape.count)
}

/// 二倍の幅の、同じ数の要素の形。
pub(super) const fn doubled(shape: Shape) -> Shape {
    Shape { lane: shape.lane.doubled(), count: shape.count }
}

impl ArmExec<'_> {
    /// 演算の値。
    pub(super) fn packed(&mut self, op: Packed) -> V128 {
        V128(self.b.intern(Node::Packed(op)))
    }

    /// 二項の演算の値。
    pub(super) fn both(&mut self, op: VectorBin, a: V128, b: V128) -> V128 {
        self.packed(Packed::Bin(op, [a, b]))
    }

    /// 単項の演算の値。
    pub(super) fn each(&mut self, op: VectorUn, a: V128) -> V128 {
        self.packed(Packed::Un(op, a))
    }

    /// 定数の値。
    #[flux_rs::spec(fn(&mut Self, u128) -> V128)]
    pub(super) fn constant(&mut self, value: u128) -> V128 {
        let [low, high] = [value, value.wrapping_shr(64)].map(sake_arm64::bits::low64);
        self.packed(Packed::Const([low, high]))
    }

    /// 全ての要素が `element` の下位の定数。
    #[flux_rs::spec(fn(&mut Self, Lane, u64) -> V128)]
    pub(super) fn all(&mut self, lane: Lane, element: u64) -> V128 {
        self.constant(sake_arm64::simd::splat(lane, element))
    }

    /// 二つの値の要素の並べ替え。`from` は、置く要素の番号から取る要素の番号 (二つ目の値の要素は [`full`] から続く)。
    #[flux_rs::spec(fn<F>(&mut Self, Lane, [V128; 2], F) -> V128)]
    pub(super) fn arranged<F: Fn(u8) -> u8>(&mut self, lane: Lane, values: [V128; 2], from: F) -> V128 {
        self.packed(Packed::Shuffle(values, order(lane, from)))
    }

    /// 全ての要素が、`value` の `index` 番目の要素。
    #[flux_rs::spec(fn(&mut Self, Lane, V128, u32) -> V128)]
    pub(super) fn repeated(&mut self, lane: Lane, value: V128, index: u32) -> V128 {
        self.arranged(lane, [value; 2], |_| small(index))
    }

    /// `n` の形の要素の後に `m` の形の要素が続く列の、`from` の番号の要素を並べる。
    #[flux_rs::spec(fn<F>(&mut Self, Shape, [V128; 2], F) -> V128)]
    pub(super) fn gathered<F: Fn(u8) -> u8>(&mut self, shape: Shape, values: [V128; 2], from: F) -> V128 {
        let (count, whole) = (small(shape.count), full(shape.lane));
        self.arranged(shape.lane, values, |at| {
            let wanted = from(at);
            match wanted.checked_sub(count) {
                Some(rest) => rest.wrapping_add(whole),
                None => wanted,
            }
        })
    }

    /// 値の下位の 64 ビットが `low`、上位が 0 の値。
    pub(super) fn low_half(&mut self, low: Value) -> V128 {
        let zero = self.b.c(0);
        self.packed(Packed::Join([low, zero]))
    }

    /// 形の外を 0 にする。
    pub(super) fn cut_to(&mut self, shape: Shape, value: V128) -> V128 {
        match extent(shape) {
            128.. => value,
            bits => {
                let kept = self.constant(u128::from(ones(bits)));
                self.both(VectorBin::And, value, kept)
            }
        }
    }

    /// V レジスタの値。
    pub(super) fn v(&self, reg: Vreg) -> V128 {
        self.now.v.get(reg.get()).copied().absent(Absent::PastEnd, V128(Value(u32::MAX)))
    }

    /// V レジスタを全て置き換える。
    pub(super) fn set_v(&mut self, reg: Vreg, value: V128) {
        if let Some(slot) = self.now.v.get_mut(reg.get()) {
            *slot = value;
        }
    }

    /// 要素の、`amount` ビットのシフト。
    #[flux_rs::spec(fn(&mut Self, Shift, Lane, V128, u32) -> V128)]
    pub(super) fn moved(&mut self, op: Shift, lane: Lane, value: V128, amount: u32) -> V128 {
        if amount == 0 {
            return value;
        }
        let by = self.b.c(u64::from(amount));
        self.packed(Packed::Shift(op, width(lane), value, by))
    }

    /// 要素の、`amount` (要素のビット数まで) の右シフト。`fraction` が `Rounded` なら最後に落ちるビットを足す。
    #[flux_rs::spec(fn(&mut Self, Sign, Lane, V128, u32, Fraction) -> V128)]
    pub(super) fn right(&mut self, sign: Sign, lane: Lane, value: V128, amount: u32, fraction: Fraction) -> V128 {
        let Some(above) = amount.checked_sub(1) else { return value };
        let whole = amount >= lane.bits();
        let down = match (sign, whole) {
            (Sign::Signed, _) => self.moved(Shift::Arithmetic, lane, value, if whole { above } else { amount }),
            (Sign::Unsigned, true) => self.constant(0),
            (Sign::Unsigned, false) => self.moved(Shift::Right, lane, value, amount),
        };
        if fraction == Fraction::Cut {
            return down;
        }
        let last = self.moved(Shift::Right, lane, value, above);
        let one = self.all(lane, 1);
        let last = self.both(VectorBin::And, last, one);
        self.both(VectorBin::Add(width(lane)), down, last)
    }

    /// 要素ごとに、a > b なら全て 1、他は 0。
    pub(super) fn over(&mut self, sign: Sign, lane: Lane, a: V128, b: V128) -> V128 {
        match (sign, short(lane)) {
            (Sign::Signed, _) => self.both(VectorBin::Greater(width(lane)), a, b),
            (Sign::Unsigned, Some(short)) => self.both(VectorBin::GreaterUnsigned(short), a, b),
            (Sign::Unsigned, None) => {
                let top = self.all(lane, 1 << 63);
                let (a, b) = (self.both(VectorBin::Xor, a, top), self.both(VectorBin::Xor, b, top));
                self.both(VectorBin::Greater(width(lane)), a, b)
            }
        }
    }

    /// 要素ごとの、大きい方か小さい方。
    pub(super) fn extreme(&mut self, most: bool, sign: Sign, lane: Lane, a: V128, b: V128) -> V128 {
        match (short(lane), most) {
            (Some(short), true) => self.both(VectorBin::Max(sign, short), a, b),
            (Some(short), false) => self.both(VectorBin::Min(sign, short), a, b),
            (None, _) => {
                let over = self.over(sign, lane, a, b);
                self.packed(Packed::Pick(over, if most { [a, b] } else { [b, a] }))
            }
        }
    }

    /// 要素ごとに、違えば全て 1、同じなら 0。
    pub(super) fn differs(&mut self, lane: Lane, a: V128, b: V128) -> V128 {
        let same = self.both(VectorBin::Equal(width(lane)), a, b);
        self.each(VectorUn::Not, same)
    }

    /// 形の中に印 `over` のある要素があれば、FPSR の飽和の印を立てる。
    pub(super) fn raise(&mut self, shape: Shape, over: V128) {
        let over = self.cut_to(shape, over);
        let marks = self.b.intern(Node::Packed(Packed::Mask(width(shape.lane), over)));
        let zero = self.b.c(0);
        let any = self.b.bin(Bin::Ult, zero, marks);
        let any = self.b.bin_n(Bin::Shl, any, SATURATED);
        self.now.status = self.b.bin(Bin::Or, self.now.status, any);
    }

    /// 飽和すべき所だけが最小の値になった `value` の、その要素を最大の値にする。
    pub(super) fn mended(&mut self, shape: Shape, value: V128) -> V128 {
        let least = self.all(shape.lane, 1u64.wrapping_shl(shape.lane.bits().wrapping_sub(1)));
        let over = self.both(VectorBin::Equal(width(shape.lane)), value, least);
        self.raise(shape, over);
        self.both(VectorBin::Xor, value, over)
    }

    /// 符号つきの要素 `value` が溢れる向きの端の値。
    pub(super) fn end_of(&mut self, lane: Lane, value: V128) -> V128 {
        let negative = self.right(Sign::Signed, lane, value, lane.bits(), Fraction::Cut);
        let most = self.all(lane, ones(lane.bits().wrapping_sub(1)));
        self.both(VectorBin::Xor, negative, most)
    }

    /// 飽和する足し算 (`add`) か引き算。
    pub(super) fn clamped(&mut self, add: bool, sign: Sign, shape: Shape, a: V128, b: V128) -> V128 {
        let lane = shape.lane;
        let plain = self.both(if add { VectorBin::Add(width(lane)) } else { VectorBin::Sub(width(lane)) }, a, b);
        let (value, over) = match (tiny(lane), sign) {
            (Some(tiny), _) => {
                let op = if add { VectorBin::AddClamped(sign, tiny) } else { VectorBin::SubClamped(sign, tiny) };
                let value = self.both(op, a, b);
                (value, self.differs(lane, value, plain))
            }
            (None, Sign::Signed) => {
                // 溢れるのは、足す二つ (引き算なら a と −b) の符号が同じで、答えの符号が違うとき。
                let (from_a, from_b) = (self.both(VectorBin::Xor, a, plain), self.both(VectorBin::Xor, b, if add { plain } else { a }));
                let over = self.both(VectorBin::And, from_a, from_b);
                let over = self.right(Sign::Signed, lane, over, lane.bits(), Fraction::Cut);
                let end = self.end_of(lane, a);
                (self.packed(Packed::Pick(over, [end, plain])), over)
            }
            (None, Sign::Unsigned) if add => {
                let over = self.over(Sign::Unsigned, lane, a, plain);
                (self.both(VectorBin::Or, plain, over), over)
            }
            (None, Sign::Unsigned) => {
                let over = self.over(Sign::Unsigned, lane, b, a);
                (self.both(VectorBin::AndNot, plain, over), over)
            }
        };
        self.raise(shape, over);
        value
    }
}
