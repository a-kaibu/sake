//! SSSE3 の、バイトを並べ直す命令 (PSHUFB・PALIGNR)。16 バイトのメモリのオペランドは 16 の倍数の番地。

use sake_isa::Alignment;
use sake_x64::inst::sse::Xmm;
use sake_x64::XmmReg;

use crate::exact::Floats;
use crate::ir::vector::{Packed, VectorBin};

use super::super::exec::Exec;
use super::bytes::order;

/// PSHUFB の番号のうち、意味を持つビット (最上位が立てば 0、他は下位の 4 ビット) を全てのバイトに並べた覆い。
const SELECTOR: u64 = 0x8F8F_8F8F_8F8F_8F8F;

impl Exec<'_> {
    /// PSHUFB: `dst` のバイトを `src` の番号で選ぶ。
    ///
    /// # 契約
    /// - 後: バイト i は、`src` のバイト i の最上位のビットが立てば 0、でなければ下位の 4 ビットの番号の `dst` のバイト @test(x64_blocks_and_their_rewrites_match_the_reference)
    pub(super) fn shuffle_bytes(&mut self, dst: XmmReg, src: Xmm) {
        let selectors = self.whole(src, Alignment::Sixteen);
        let bytes = self.xmm(dst);
        // Swizzle は 16 以上の番号を 0 にするので、覆った後の 0x80 以上の番号は 0 になる。
        let mask = self.vector(Packed::Const([SELECTOR, SELECTOR]));
        let index = self.vector(Packed::Bin(VectorBin::And, [selectors, mask]));
        let value = self.vector(Packed::Bin(VectorBin::Swizzle, [bytes, index]));
        self.set_xmm(dst, value);
    }

    /// PALIGNR: `dst` (上) と `src` (下) を並べた 32 バイトを `count` バイト下へずらした下の 16 バイト。
    ///
    /// # 契約
    /// - 後: `count` が 32 以上なら 0。メモリのオペランドは `count` によらず読む @test(x64_blocks_and_their_rewrites_match_the_reference)
    pub(super) fn align_right(&mut self, count: u8, dst: XmmReg, src: Xmm) {
        let low = self.whole(src, Alignment::Sixteen);
        let high = self.xmm(dst);
        let value = match count {
            0..=16 => self.vector(Packed::Shuffle([low, high], order(|at| at.saturating_add(count)))),
            // 下の値は全て外へ出て、上の値の上から 0 が入る (二つ目の値の 16 番は 0)。
            17..=31 => {
                let zero = self.vector(Packed::Const([0, 0]));
                let beyond = count.saturating_sub(16);
                self.vector(Packed::Shuffle([high, zero], order(|at| at.saturating_add(beyond).min(16))))
            }
            32.. => self.vector(Packed::Const([0, 0])),
        };
        self.set_xmm(dst, value);
    }
}
