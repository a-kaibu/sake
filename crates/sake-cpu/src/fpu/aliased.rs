//! MMX が読み書きする、x87 のレジスタと同じ記憶。

use crate::f80::F80;
use crate::state::RegBits;
use super::{Fpu};

/// MMX の状態に移った x87 の状態 (TOP が 0 で、全てのレジスタが空きでない)。作れるのは [`Fpu::enter_mmx`] だけで、
/// MM レジスタを書くのはこれを通す (移らずに MM レジスタを書くことは書けない)。
pub struct MmxState<'a> {
    /// 移った x87 の状態。
    pub(super) fpu: &'a mut Fpu,
}

impl MmxState<'_> {
    /// MM`i` を `value` にする: 物理的なレジスタ R`i` の仮数を `value`、符号と指数 (ビット 64 から 79) を全て 1 にする。
    ///
    /// # 契約
    /// - 後: R(`i` の下位 3 ビット) が仮数 `value`・符号と指数が 0xFFFF @test(mmx_registers_overlap_the_x87_registers)
    #[flux_rs::spec(fn(&mut Self, RegBits, u64))]
    pub fn set(&mut self, i: RegBits, value: u64) {
        if let Some(slot) = self.fpu.regs.get_mut(usize::from(i % 8)) {
            *slot = F80 { significand: value, sign_exponent: u16::MAX };
        }
    }
}
