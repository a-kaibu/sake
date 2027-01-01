//! 暗号の命令の解読。語の全体が決まった形なので、SIMD の欄の読み方に依らない。

use super::vreg;
use crate::bits::field;
use crate::inst::{AesOp, Crypto, Sha, ShaPair};

/// 暗号の命令。
pub(super) const fn decode(word: u32) -> Option<Crypto> {
    let (rd, rn, rm) = (vreg(word, 0), vreg(word, 5), vreg(word, 16));
    // PMULL・PMULL2 (1Q)。
    if word & 0xBFE0_FC00 == 0x0EE0_E000 {
        return Some(Crypto::PolyLong { high: field(word, 30, 1) == 1, rd, rn, rm });
    }
    let op = match word & 0xFFFF_FC00 {
        0x4E28_4800 => return Some(Crypto::Aes { op: AesOp::Encrypt, rd, rn }),
        0x4E28_5800 => return Some(Crypto::Aes { op: AesOp::Decrypt, rd, rn }),
        0x4E28_6800 => return Some(Crypto::Aes { op: AesOp::Mix, rd, rn }),
        0x4E28_7800 => return Some(Crypto::Aes { op: AesOp::Unmix, rd, rn }),
        0x5E28_0800 => return Some(Crypto::ShaPair { op: ShaPair::Rotate, rd, rn }),
        0x5E28_1800 => return Some(Crypto::ShaPair { op: ShaPair::Schedule1, rd, rn }),
        0x5E28_2800 => return Some(Crypto::ShaPair { op: ShaPair::Schedule256, rd, rn }),
        _ => match word & 0xFFE0_FC00 {
            0x5E00_0000 => Sha::Choose,
            0x5E00_1000 => Sha::Parity,
            0x5E00_2000 => Sha::Majority,
            0x5E00_3000 => Sha::Schedule0,
            0x5E00_4000 => Sha::Hash256Low,
            0x5E00_5000 => Sha::Hash256High,
            0x5E00_6000 => Sha::Schedule256,
            _ => return None,
        },
    };
    Some(Crypto::Sha { op, rd, rn, rm })
}
