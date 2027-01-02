//! PMULL・PMULL2 (1Q)。

use sake_arm64::Vreg;

use super::super::exec::ArmExec;
use crate::ciphers::Carryless as _;
use crate::exact::Floats as _;
use crate::ir::V128;
use crate::ir::vector::Half;

impl ArmExec<'_> {
    /// PMULL・PMULL2 (1Q)。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ値 @test(arm64_crypto_matches_the_reference)
    pub(super) fn polynomial_long(&mut self, high: bool, registers: [Vreg; 2]) -> V128 {
        let half = if high { Half::High } else { Half::Low };
        let [a, b] = registers.map(|reg| {
            let value = self.v(reg);
            self.half(value, half)
        });
        self.carryless_words(a, b)
    }
}
