//! AES-NI と PCLMULQDQ。16 バイトのメモリのオペランドは 16 の倍数の番地。

use sake_x64::inst::sse::{AesRound, Xmm};
use sake_x64::XmmReg;

use crate::ciphers::{Aes as _, Carryless as _, Ciphers, UNROWS};
use crate::exact::Floats;
use crate::ir::vector::{Half, Packed, VectorBin};
use crate::ir::{Bin, Value, V128};
use sake_isa::Alignment;
use sake_num::{Absent, OrAbsent as _};

use super::super::exec::Exec;
use super::bytes::order;

/// AESKEYGENASSIST の結果のバイトが、置き換えた値のどのバイトから来るか: 語 1・回した語 1・語 3・回した語 3。
const ASSIST: [u8; 16] = [4, 5, 6, 7, 5, 6, 7, 4, 12, 13, 14, 15, 13, 14, 15, 12];

impl Ciphers for Exec<'_> {
    fn number(&mut self, value: u64) -> Value {
        self.b.c(value)
    }

    fn word(&mut self, op: Bin, a: Value, b: Value) -> Value {
        self.b.bin(op, a, b)
    }
}

impl Exec<'_> {
    /// AESENC・AESENCLAST・AESDEC・AESDECLAST。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ値 @test(x64_blocks_and_their_rewrites_match_the_reference)
    pub(super) fn aes_round(&mut self, kind: AesRound, dst: XmmReg, src: Xmm) {
        let key = self.whole(src, Alignment::Sixteen);
        let state = self.xmm(dst);
        let zero = self.vector(Packed::Const([0, 0]));
        let substituted = self.substitute_round(matches!(kind, AesRound::Decrypt | AesRound::DecryptLast), state, zero);
        let mixed = match kind {
            AesRound::EncryptLast | AesRound::DecryptLast => substituted,
            AesRound::Encrypt => self.mix_columns(substituted),
            AesRound::Decrypt => self.unmix_columns(substituted),
        };
        let value = self.lanewise(VectorBin::Xor, mixed, key);
        self.set_xmm(dst, value);
    }

    /// AESIMC。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ値 @test(x64_blocks_and_their_rewrites_match_the_reference)
    pub(super) fn aes_inverse_mix(&mut self, dst: XmmReg, src: Xmm) {
        let source = self.whole(src, Alignment::Sixteen);
        let value = self.unmix_columns(source);
        self.set_xmm(dst, value);
    }

    /// AESKEYGENASSIST。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ値 @test(x64_blocks_and_their_rewrites_match_the_reference)
    pub(super) fn aes_key_assist(&mut self, constant: u8, dst: XmmReg, src: Xmm) {
        let source = self.whole(src, Alignment::Sixteen);
        // 置き換えの段は行を移すので、先に逆に移しておくと置き換えだけになる。
        let zero = self.vector(Packed::Const([0, 0]));
        let arranged = self.moved(source, |at| UNROWS.get(usize::from(at)).copied().absent(Absent::PastEnd, at));
        let substituted = self.substitute_round(false, arranged, zero);
        let words = self.vector(Packed::Shuffle([substituted; 2], order(|at| ASSIST.get(usize::from(at)).copied().absent(Absent::PastEnd, at))));
        // 回した語 (バイト 4 と 12 から) に定数を足す。
        let half = u64::from(constant) << 32;
        let constants: V128 = self.vector(Packed::Const([half, half]));
        let value = self.lanewise(VectorBin::Xor, words, constants);
        self.set_xmm(dst, value);
    }

    /// PCLMULQDQ。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ値 @test(x64_blocks_and_their_rewrites_match_the_reference)
    pub(super) fn carryless_multiply(&mut self, select: u8, dst: XmmReg, src: Xmm) {
        let second = self.whole(src, Alignment::Sixteen);
        let first = self.xmm(dst);
        let a = self.half(first, if select & 1 == 0 { Half::Low } else { Half::High });
        let b = self.half(second, if select & 0x10 == 0 { Half::Low } else { Half::High });
        let value = self.carryless_words(a, b);
        self.set_xmm(dst, value);
    }
}
