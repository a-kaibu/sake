//! 要素ごとに違う量のシフト (SSHL・USHL と、丸め・飽和の付くもの)。量は二つ目の元の要素の下位 8 ビットの符号つきの値で、負なら右へ。

use sake_arm64::inst::{Lane, MemSize, Shape};
use sake_cpu::inst::sse::{Lane as Width, Shift};
use crate::ir::{Bin, Node, V128, Value};
use crate::ir::vector::{Packed, VectorBin, VectorUn};
use crate::arm64::exec::ArmExec;
use crate::arm64::vector::{full, width};

/// 同じ幅の splat の元の一語。節を読むだけで builder の状態は変えない。
fn splat_count<W, I>(nodes: &[Node<W, I, Packed>], value: V128, wanted: Width) -> Option<Value> {
    let Node::Packed(Packed::Splat(source, count)) = nodes.get(value.0.index())? else { return None };
    (*source == wanted).then_some(*count)
}

impl ArmExec<'_> {
    /// 要素ごとに `count` (0 から 127) だけずらす。要素の幅以上なら、全ての値を出し切った結果にする。
    fn shifted_by(&mut self, direction: Shift, lane: Lane, mut value: V128, count: V128) -> V128 {
        let top = lane.bits().wrapping_sub(1);
        // 幅より小さい量は、量のビットごとに 2 の冪ずつずらす。
        let used = lane.bits().trailing_zeros();
        for at in 0..used {
            let mask = self.bit_mask(lane, count, at);
            let moved = self.moved(direction, lane, value, 1u32.wrapping_shl(at));
            value = self.packed(Packed::Pick(mask, [moved, value]));
        }
        let (above, zero) = (self.right(false, lane, count, used, false), self.constant(0));
        let big = self.differs(lane, above, zero);
        let emptied = match direction {
            Shift::Arithmetic => self.right(true, lane, value, top, false),
            Shift::Left | Shift::Right => zero,
        };
        self.packed(Packed::Pick(big, [emptied, value]))
    }

    /// 幅の外までずらしたとき 0 になる、全ての要素で量が同じシフト。
    fn shift_or_zero(&mut self, direction: Shift, lane: Lane, value: V128, count: Value, limit: Value) -> V128 {
        let inside = self.b.bin(Bin::Ult, count, limit);
        let zero = self.b.c(0);
        let mask = self.b.bin(Bin::Sub, zero, inside);
        let mask = self.packed(Packed::Splat(Width::Q, mask));
        let moved = self.packed(Packed::Shift(direction, width(lane), value, count));
        self.both(VectorBin::And, moved, mask)
    }

    /// 同じ幅の DUP が全ての要素を作ったとき、量の下位 8 ビットは一語から取り出せる。
    /// 算術右シフトは幅を超えたら符号だけになるように量を止める。左と論理右は幅の外を 0 にする。
    fn uniform_shift(&mut self, signed: bool, lane: Lane, value: V128, count: Value) -> V128 {
        let amount = self.b.sign_extend(MemSize::B1, count);
        let limit = self.b.c(u64::from(lane.bits()));
        let zero = self.b.c(0);
        let down = self.b.bin(Bin::Sub, zero, amount);
        let left = self.shift_or_zero(Shift::Left, lane, value, amount, limit);
        if signed {
            let inside = self.b.bin(Bin::Ult, down, limit);
            let last = self.b.c(u64::from(lane.bits().wrapping_sub(1)));
            let clamped = self.b.select(inside, down, last);
            let right = self.packed(Packed::Shift(Shift::Arithmetic, width(lane), value, clamped));
            let negative = self.b.bin_n(Bin::Sar, amount, 63);
            let mask = self.packed(Packed::Splat(Width::Q, negative));
            self.packed(Packed::Pick(mask, [right, left]))
        } else {
            // 量が 0 のときは両方とも元の値、それ以外では片方が幅の外になって 0。
            let right = self.shift_or_zero(Shift::Right, lane, value, down, limit);
            self.both(VectorBin::Or, left, right)
        }
    }

    /// レジスタで量を決めるシフト。
    ///
    /// # 契約
    /// - 後: 参照実行器の shift_by と同じ値と QC @test(arm64_vector_shifts_by_register_match_the_reference) @test(arm64_uniform_vector_shifts_match_the_reference)
    pub(super) fn variable_shift(&mut self, signed: bool, shape: Shape, (round, saturate): (bool, bool), n: V128, m: V128) -> V128 {
        let lane = shape.lane;
        if !round && !saturate && shape.count == u32::from(full(lane))
            && let Some(count) = splat_count(&self.b.nodes, m, width(lane))
        {
            return self.uniform_shift(signed, lane, n, count);
        }
        let spare = lane.bits().wrapping_sub(8);
        let raised = self.moved(Shift::Left, lane, m, spare);
        let amount = self.right(true, lane, raised, spare, false);
        let negative = self.right(true, lane, amount, lane.bits().wrapping_sub(1), false);
        let right = if signed { Shift::Arithmetic } else { Shift::Right };

        let mut left = self.shifted_by(Shift::Left, lane, n, amount);
        if saturate {
            // 戻して元の値にならなければ溢れた。
            let back = self.shifted_by(right, lane, left, amount);
            let differs = self.differs(lane, back, n);
            let over = self.both(VectorBin::AndNot, differs, negative);
            self.raise(shape, over);
            left = if signed {
                let end = self.end_of(lane, n);
                self.packed(Packed::Pick(over, [end, left]))
            } else {
                self.both(VectorBin::Or, left, over)
            };
        }

        // 右へ d (1 以上) ずらす値は、d − 1 (量の反転) だけずらした値を、さらに 1 ずらしたもの。落ちた最後のビットで丸める。
        let less = self.each(VectorUn::Not, amount);
        let almost = self.shifted_by(right, lane, n, less);
        let mut down = self.moved(right, lane, almost, 1);
        if round {
            let one = self.all(lane, 1);
            let dropped = self.both(VectorBin::And, almost, one);
            down = self.both(VectorBin::Add(width(lane)), down, dropped);
        }
        self.packed(Packed::Pick(negative, [down, left]))
    }
}
