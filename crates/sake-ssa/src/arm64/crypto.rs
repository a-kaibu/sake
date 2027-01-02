//! 暗号の命令の持ち上げ。AES と SHA の語の並びは 128 ビットの演算で、SHA の四段と多項式の積は一語の演算で作る。

use sake_arm64::Vreg;
use sake_arm64::inst::{AesOp, Crypto, Sha, ShaPair};

use super::exec::ArmExec;
use crate::ciphers::{Aes as _, Ciphers};
use crate::ir::{Bin, Value};
use crate::ir::V128;

mod poly;
mod schedule;
mod sha;

impl Ciphers for ArmExec<'_> {
    fn number(&mut self, value: u64) -> Value {
        self.b.c(value)
    }

    fn word(&mut self, op: Bin, a: Value, b: Value) -> Value {
        self.b.bin(op, a, b)
    }
}

impl ArmExec<'_> {
    /// 暗号の命令を持ち上げる。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ値を V レジスタに書く @test(arm64_crypto_matches_the_reference)
    pub(super) fn crypto(&mut self, inst: Crypto) {
        let (rd, value) = match inst {
            Crypto::Aes { op, rd, rn } => (rd, self.aes(op, [rd, rn])),
            Crypto::Sha { op, rd, rn, rm } => (rd, self.sha(op, [rd, rn, rm])),
            Crypto::ShaPair { op, rd, rn } => (rd, self.sha_pair(op, [rd, rn])),
            Crypto::PolyLong { high, rd, rn, rm } => (rd, self.polynomial_long(high, [rn, rm])),
        };
        self.set_v(rd, value);
    }

    fn aes(&mut self, op: AesOp, [rd, rn]: [Vreg; 2]) -> V128 {
        let n = self.v(rn);
        match op {
            AesOp::Encrypt | AesOp::Decrypt => {
                let d = self.v(rd);
                self.substitute_round(op == AesOp::Decrypt, d, n)
            }
            AesOp::Mix => self.mix_columns(n),
            AesOp::Unmix => self.unmix_columns(n),
        }
    }

    fn sha(&mut self, op: Sha, registers: [Vreg; 3]) -> V128 {
        let [d, n, m] = registers.map(|reg| self.v(reg));
        match op {
            Sha::Choose => self.sha1_rounds(sha::Mix::Choose, d, n, m),
            Sha::Parity => self.sha1_rounds(sha::Mix::Parity, d, n, m),
            Sha::Majority => self.sha1_rounds(sha::Mix::Majority, d, n, m),
            Sha::Hash256Low => self.sha256_rounds(d, n, m)[0],
            Sha::Hash256High => self.sha256_rounds(n, d, m)[1],
            Sha::Schedule0 => self.sha1_schedule0([d, n, m]),
            Sha::Schedule256 => self.sha256_schedule1([d, n, m]),
        }
    }

    fn sha_pair(&mut self, op: ShaPair, registers: [Vreg; 2]) -> V128 {
        let [d, n] = registers.map(|reg| self.v(reg));
        match op {
            ShaPair::Rotate => self.sha1_rotate(n),
            ShaPair::Schedule1 => self.sha1_schedule1([d, n]),
            ShaPair::Schedule256 => self.sha256_schedule0([d, n]),
        }
    }
}
