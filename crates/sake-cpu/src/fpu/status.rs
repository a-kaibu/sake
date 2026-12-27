//! 制御語と状態語と、保留した例外。

use crate::state::Masked;
use crate::f80::Exceptions;
use super::{BUSY, CONTROL, CONTROL_FIXED, EXCEPTIONS, FloatPending, Fpu, KEPT, STACK_FAULT, SUMMARY, TOP_SHIFT};

impl Fpu {
    /// 制御語。
    ///
    /// # 契約
    /// - 後: 制御語 @test(fpu_registers_follow_the_stack_top)
    #[must_use]
    pub const fn control(&self) -> u16 {
        self.control
    }

    /// 制御語を書く (FLDCW)。
    ///
    /// # 契約
    /// - 後: 制御語が `control` の書けるビットと常に 1 のビット 6 @test(fpu_registers_follow_the_stack_top)
    #[flux_rs::spec(fn(&mut Self, u16))]
    pub const fn set_control(&mut self, control: u16) {
        self.control = (control & CONTROL) | CONTROL_FIXED;
    }

    /// 隠していない例外のフラグが立っているか (ES)。
    ///
    /// # 契約
    /// - 後: 制御語で隠していない例外のフラグが立っていれば `true` (状態語の ES) @kani(fpu_words_round_trip) @test(fpu_registers_follow_the_stack_top)
    #[must_use]
    pub const fn pending(&self) -> bool {
        self.status & !self.control & EXCEPTIONS != 0
    }

    /// 待っている隠していない例外 (#MF で渡すもの)。
    ///
    /// # 契約
    /// - 後: 制御語で隠していない例外のフラグと SF @test(x87_waits_raise_the_pending_float_error)
    #[must_use]
    pub const fn pending_error(&self) -> FloatPending {
        FloatPending { unmasked: Exceptions::from_bits(self.status & !self.control & EXCEPTIONS), stack_fault: self.status & STACK_FAULT != 0 }
    }

    /// 状態語 (TOP、ES、B を含む)。
    ///
    /// # 契約
    /// - 後: 持つビット (例外、SF、条件の符号) と TOP、隠していない例外があれば ES と B を立てた状態語 @kani(fpu_words_round_trip)
    #[must_use]
    pub fn status(&self) -> u16 {
        let summary = if self.pending() { SUMMARY | BUSY } else { 0 };
        self.status | summary | (u16::from(self.top & 7) << TOP_SHIFT)
    }

    /// 状態語を書く (FLDENV)。TOP も変わる。ES と B は書いた値によらず決まる。
    ///
    /// # 契約
    /// - 後: 持つビットと TOP が `status` のもの。ES と B は書いた値によらず、隠していない例外から決まる @kani(fpu_words_round_trip)
    #[flux_rs::spec(fn(&mut Self, u16))]
    pub const fn set_status(&mut self, status: u16) {
        self.status = status & KEPT;
        // TOP はビット 11 から 13。2048 で割った下位のバイトの 8 の剰余 (剰余なら篩型の検査器が範囲を追える)。
        let [field, _] = (status / 2048).to_le_bytes();
        self.top = field % 8;
    }

    /// 状態語の `mask` のビットを `value` のものにする ([`KEPT`] の中だけ)。
    ///
    /// # 契約
    /// - 後: 持つビットのうち `mask` のビットが `value` のもの、他は前のまま @test(fpu_registers_follow_the_stack_top)
    #[flux_rs::spec(fn(&mut Self, Masked<u16>))]
    pub const fn set_status_bits(&mut self, Masked { mask, value }: Masked<u16>) {
        let mask = mask & KEPT;
        self.status = (self.status & !mask) | (value & mask);
    }
}
