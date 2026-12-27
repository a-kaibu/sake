//! XMM の半分を持つローカルの読み書き。

use sake_num::{Absent, Clamped, OrAbsent as _};
use sake_ssa::ir::{Effect, Float, Node, Value};
use super::{HIGH_LANE, LOW_LANE, ScalarFact, bit, both, half, half_offset, reads, writes};

impl crate::tier::Tier<'_> {
    /// 半分 `half` の局所変数。
    pub(in crate::tier) fn half_local(&self, half: usize) -> u32 {
        self.xmm.locals.get(half).copied().flatten().absent(Absent::PastEnd, u32::MAX)
    }

    /// 入口で、読むか書く半分を状態の記憶から局所変数へ読む。
    pub(in crate::tier) fn load_halves(&mut self) {
        if self.xmm.count == 0 {
            return;
        }
        for (half, local) in self.xmm.locals.into_iter().enumerate() {
            if let Some(local) = local {
                self.konst(0);
                self.op(wasm_encoder::Instruction::I64Load(crate::emit::at(half_offset(half), 3)));
                self.op(wasm_encoder::Instruction::LocalSet(local));
            }
        }
    }

    /// 抜ける前に、書いた半分 (`xmm_dirty`) を局所変数から状態の記憶へ書く。v128 の写しが新しい XMM
    /// (`vec_stale`) の半分は写しから取り出して書く (抜け道の中だけで、局所変数は変えない)。
    pub(in crate::tier) fn flush_halves(&mut self) {
        use wasm_encoder::Instruction;
        if self.xmm_dirty == 0 {
            return;
        }
        for (half, local) in self.xmm.locals.into_iter().enumerate() {
            if let Some(local) = local
                && self.xmm_dirty & bit(half) != 0
            {
                self.konst(0);
                match self.stale_vector(half) {
                    Some(vector) => {
                        self.op(Instruction::LocalGet(vector));
                        self.op(Instruction::I64x2ExtractLane(u8::from(half & 1 != 0)));
                    }
                    None => self.op(Instruction::LocalGet(local)),
                }
                self.op(Instruction::I64Store(crate::emit::at(half_offset(half), 3)));
            }
        }
    }

    /// 半分 `half` の XMM の v128 の写しが半分の局所変数より新しければ、写しの局所変数。
    pub(super) fn stale_vector(&self, half: usize) -> Option<u32> {
        let xmm = half >> 1;
        let stale = self.vec_stale & 1u8.unbounded_shl(u32::clamped(xmm)) != 0;
        if stale { self.xmm.vectors.get(xmm).copied().flatten() } else { None }
    }

    /// 作用 `k` (パックの計算でない) が読むか書く半分のビット: XMM の欄の読み書き・スカラーの計算の書く半分と直に読む
    /// 半分・半分から書く広い書き込みの半分・丸ごと写す半分。パックの計算は v128 の写しを使うので 0、量を読むシフトは量の半分だけ。
    pub(super) fn halves_used(&self, k: u32, effect: Effect) -> u16 {
        let at = usize::clamped(k);
        let listed = |list: &[Option<usize>]| list.get(at).copied().flatten().map(bit).absent(Absent::PastEnd, 0);
        let stored = self.xmm.store_halves.get(at).copied().flatten().map(|[low, high]| bit(low) | bit(high)).absent(Absent::PastEnd, 0);
        match effect {
            Effect::Float(Float::Packed { .. } | Float::Vector { .. }) => 0,
            // シフトの書く XMM は写しを使い、量は直に読む半分から読む。
            Effect::Float(Float::Shift { .. }) => listed(&self.xmm.direct),
            Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Float(Float::Scalar { .. } | Float::FromInt { .. } | Float::FromInts { .. } | Float::ToInt { .. } | Float::ToIntPair { .. } | Float::Resize { .. } | Float::CompareFlags { .. }) | Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::Mxcsr | Effect::X87Wait | Effect::X87(_) => {
                reads(effect) | writes(effect) | listed(&self.xmm.direct) | listed(&self.xmm.copy) | stored
            }
        }
    }

    /// 作用 `k` の前に、その作用が使う半分の XMM で v128 の写しの方が新しいものを、写しから半分の局所変数へ戻す
    /// (本筋で、どの道でも通る所に置く)。
    #[flux_rs::spec(fn(&mut Self, u32, Effect) -> ())]
    pub(in crate::tier) fn settle_halves(&mut self, k: u32, effect: Effect) {
        if self.vec_stale == 0 {
            return;
        }
        let used = self.halves_used(k, effect);
        self.settle_mask(used);
    }

    /// 半分のビット `used` を含む vec_stale の XMM を、写しから半分の局所変数へ戻す (`u16::MAX` なら全て)。
    #[flux_rs::spec(fn(&mut Self, u16) -> ())]
    pub(in crate::tier) fn settle_mask(&mut self, used: u16) {
        use wasm_encoder::Instruction;
        for xmm in 0u8..8 {
            let mark = 1u8 << xmm;
            if self.vec_stale & mark == 0 || used & both(xmm) == 0 {
                continue;
            }
            let vector = self.xmm.vectors.get(usize::from(xmm)).copied().flatten().absent(Absent::PastEnd, u32::MAX);
            for (lane, index) in [(0u8, 0u8), (2, 1)] {
                self.op(Instruction::LocalGet(vector));
                self.op(Instruction::I64x2ExtractLane(index));
                self.op(Instruction::LocalSet(self.half_local(half(xmm, lane))));
            }
            self.vec_stale &= !mark;
        }
    }

    /// XMM の欄の読み出し (作用 `k`): 半分の局所変数から欄を取り出す。値を直に読む計算と組だけが使うなら何も作らない
    /// ([`Plan::silent`])。
    #[flux_rs::spec(fn(&mut Self, u32, u8, u8) -> ())]
    pub(in crate::tier) fn xmm_load(&mut self, k: u32, xmm: u8, lane: u8) {
        use wasm_encoder::Instruction;
        if self.xmm.silent.get(usize::clamped(k)).copied().absent(Absent::PastEnd, false) {
            return;
        }
        self.op(Instruction::LocalGet(self.half_local(half(xmm, lane))));
        if lane & 1 != 0 {
            self.op(Instruction::I64Const(32));
            self.op(Instruction::I64ShrU);
        }
        self.op(Instruction::I32WrapI64);
        self.yielded(k);
    }

    /// XMM の欄の書き込み (作用 `k`)。組の一つ目は何も作らず、二つ目が二つの値で半分を一度に書く ([`Plan::paired`])。
    /// 組の二つの値が受け渡しの領域の 8 バイトなら、そこから直に読む ([`Plan::wide`])。
    #[flux_rs::spec(fn(&mut Self, u32, u8, u8, Value) -> ())]
    pub(in crate::tier) fn xmm_store(&mut self, k: u32, xmm: u8, lane: u8, value: Value) {
        use wasm_encoder::Instruction;
        let at = usize::clamped(k);
        let paired = |at: usize| self.xmm.paired.get(at).copied().absent(Absent::PastEnd, false);
        let half = half(xmm, lane);
        // 組の二つ目なら一つ目の値 (下位の欄)。
        let first = at.checked_sub(1).filter(|before| paired(*before)).and_then(|before| match self.block.effect(before) {
            Some(Effect::XmmStore { value, xmm: _, lane: _ }) => Some(value),
            Some(Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::Mxcsr | Effect::X87Wait | Effect::X87(_) | Effect::XmmLoad { .. } | Effect::Float(_)) | None => None,
        });
        if let Some(offset) = self.xmm.wide.get(at).copied().flatten() {
            self.konst(0);
            self.op(Instruction::I64Load(crate::fast::at_scratch(offset)));
            self.op(Instruction::LocalSet(self.half_local(half)));
            self.wrote_half(half, None);
        } else if let Some(source) = self.xmm.copy.get(at).copied().flatten() {
            // 半分を丸ごと写す (値の種類も同じ)。
            let known = self.xmm_known.get(source).copied().flatten().map(|size| ScalarFact { size, from_i32: self.xmm_from_i32(source) });
            self.op(Instruction::LocalGet(self.half_local(source)));
            self.op(Instruction::LocalSet(self.half_local(half)));
            self.wrote_half(half, known);
        } else if !paired(at) {
            match (first, lane & 1 == 0) {
                (Some(low), _) => self.store_half(half, Some(low), Some(value)),
                (None, true) => self.store_half(half, Some(value), None),
                (None, false) => self.store_half(half, None, Some(value)),
            }
        }
    }

    /// 半分 `half` の下位の欄を `low` に、上位の欄を `high` にする (None の欄は今の値のまま)。書いた値の種類は分からなく
    /// なる。
    #[flux_rs::spec(fn(&mut Self, usize, Option<Value>, Option<Value>) -> ())]
    pub(in crate::tier) fn store_half(&mut self, half: usize, low: Option<Value>, high: Option<Value>) {
        use wasm_encoder::Instruction;
        let local = self.half_local(half);
        let konst = |value: Option<Value>| match value.and_then(|value| self.block.node(value)) {
            Some(Node::Const(k)) => Some(u64::from(k)),
            Some(Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..)) | None => None,
        };
        match (low, high, konst(low), konst(high)) {
            (Some(_), Some(_), Some(low), Some(high)) => self.op(Instruction::I64Const((high << 32 | low).cast_signed())),
            (Some(low), Some(high), _, high_const) => {
                self.lane_bits(low, false);
                if high_const != Some(0) {
                    self.lane_bits(high, true);
                    self.op(Instruction::I64Or);
                }
            }
            (Some(low), None, _, _) => self.merge_lane(local, low, false),
            (None, Some(high), _, _) => self.merge_lane(local, high, true),
            (None, None, _, _) => return,
        }
        self.op(Instruction::LocalSet(local));
        self.wrote_half(half, None);
    }

    /// 値 `value` を i64 にして積む (`upper` なら上位の欄の位置へずらす)。
    pub(super) fn lane_bits(&mut self, value: Value, upper: bool) {
        use wasm_encoder::Instruction;
        self.value(value);
        self.op(Instruction::I64ExtendI32U);
        if upper {
            self.op(Instruction::I64Const(32));
            self.op(Instruction::I64Shl);
        }
    }

    /// 半分の局所変数 `local` の一つの欄 (`upper` なら上位) を値 `value` に置き換えた i64 を積む。
    #[flux_rs::spec(fn(&mut Self, u32, Value, bool) -> ())]
    pub(super) fn merge_lane(&mut self, local: u32, value: Value, upper: bool) {
        use wasm_encoder::Instruction;
        self.op(Instruction::LocalGet(local));
        self.op(Instruction::I64Const(if upper { LOW_LANE } else { HIGH_LANE }.cast_signed()));
        self.op(Instruction::I64And);
        self.lane_bits(value, upper);
        self.op(Instruction::I64Or);
    }

    /// 半分 `half` の値が符号付き i32 から作られたと分かっているか。精度を変えて読むとき、この由来は使わない。
    pub(in crate::tier) fn xmm_from_i32(&self, half: usize) -> bool {
        self.xmm_i32_origin & bit(half) != 0
    }

    /// 半分 `half` に入れた値の精度と由来を一緒に記す。パックの写しにだけ書いた場合にも使う。
    #[flux_rs::spec(fn(&mut Self, usize, Option<ScalarFact>) -> ())]
    pub(in crate::tier) fn set_xmm_fact(&mut self, half: usize, fact: Option<ScalarFact>) {
        if let Some(slot) = self.xmm_known.get_mut(half) {
            *slot = fact.map(|fact| fact.size);
            let mark = bit(half);
            if fact.is_some_and(|fact| fact.from_i32) {
                self.xmm_i32_origin |= mark;
            } else {
                self.xmm_i32_origin &= !mark;
            }
        }
    }

    /// 半分 `half` を書いたと記す (以後の抜け道が書き戻す)。分かっていた値の種類は `known` にする。
    #[flux_rs::spec(fn(&mut Self, usize, Option<ScalarFact>) -> ())]
    pub(in crate::tier) fn wrote_half(&mut self, half: usize, known: Option<ScalarFact>) {
        self.xmm_dirty |= bit(half);
        self.set_xmm_fact(half, known);
        // XMM の v128 の写しは古くなり、全ての欄の種類も分からなくなる (パックの計算は書いた後で記し直す)。
        let xmm = half >> 1;
        self.vec_valid &= !1u8.unbounded_shl(u32::clamped(xmm));
        if let Some(slot) = self.vec_known.get_mut(xmm) {
            *slot = None;
        }
    }
}
