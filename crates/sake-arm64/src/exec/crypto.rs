//! 暗号の命令の実行。失敗しない。

use crate::crypto::{self, Factors, Three, Two};
use crate::inst::{AesOp, Crypto, Sha, ShaPair};
use crate::state::Cpu;

/// 命令を実行する (PC は変えない)。
#[flux_rs::spec(fn(&mut Cpu, Crypto))]
pub(super) fn execute(cpu: &mut Cpu, inst: Crypto) {
    let (rd, value) = match inst {
        Crypto::Aes { op, rd, rn } => {
            let (d, n) = (cpu.vector(rd), cpu.vector(rn));
            let value = match op {
                AesOp::Encrypt => crypto::encrypt(Two { d, n }),
                AesOp::Decrypt => crypto::decrypt(Two { d, n }),
                AesOp::Mix => crypto::mix(n),
                AesOp::Unmix => crypto::unmix(n),
            };
            (rd, value)
        }
        Crypto::Sha { op, rd, rn, rm } => {
            let registers = Three { d: cpu.vector(rd), n: cpu.vector(rn), m: cpu.vector(rm) };
            let value = match op {
                Sha::Choose => crypto::sha1_choose(registers),
                Sha::Parity => crypto::sha1_parity(registers),
                Sha::Majority => crypto::sha1_majority(registers),
                Sha::Schedule0 => crypto::sha1_schedule0(registers),
                Sha::Hash256Low => crypto::sha256_low(registers),
                Sha::Hash256High => crypto::sha256_high(registers),
                Sha::Schedule256 => crypto::sha256_schedule1(registers),
            };
            (rd, value)
        }
        Crypto::ShaPair { op, rd, rn } => {
            let (d, n) = (cpu.vector(rd), cpu.vector(rn));
            let value = match op {
                ShaPair::Rotate => crypto::sha1_rotate(n),
                ShaPair::Schedule1 => crypto::sha1_schedule1(Two { d, n }),
                ShaPair::Schedule256 => crypto::sha256_schedule0(Two { d, n }),
            };
            (rd, value)
        }
        Crypto::PolyLong { high, rd, rn, rm } => {
            let from = if high { 64 } else { 0 };
            let half = |value: u128| crate::bits::low64(value.wrapping_shr(from));
            (rd, crypto::polynomial_multiply(Factors { left: half(cpu.vector(rn)), right: half(cpu.vector(rm)) }))
        }
    };
    cpu.set_vector(rd, value);
}
