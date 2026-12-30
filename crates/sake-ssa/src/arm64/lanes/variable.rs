//! 要素ごとに違う量のシフト (SSHL・USHL と、丸め・飽和の付くもの)。量は二つ目の元の要素の下位 8 ビットの符号つきの値で、負なら右へ。

use sake_arm64::inst::{Lane, Shape};
use sake_cpu::inst::sse::Shift;
use crate::ir::V128;
use crate::ir::vector::{Packed, VectorBin, VectorUn};
use crate::arm64::exec::ArmExec;
use crate::arm64::vector::width;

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

    /// レジスタで量を決めるシフト。
    ///
    /// # 契約
    /// - 後: 参照実行器の shift_by と同じ値と QC @test(arm64_vector_shifts_by_register_match_the_reference)
    pub(super) fn variable_shift(&mut self, signed: bool, shape: Shape, (round, saturate): (bool, bool), n: V128, m: V128) -> V128 {
        let lane = shape.lane;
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
