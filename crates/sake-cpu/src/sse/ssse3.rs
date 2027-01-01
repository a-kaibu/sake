//! SSSE3 の MMX の形の計算。

use sake_isa::Operands;
use sake_num::{Absent, OrAbsent};

use crate::f80::low;
use crate::inst::mmx::Ssse3;

/// 一つ目のオペランド `a` と二つ目のオペランド `b` に `op` を当てた 64 ビット。
pub(crate) fn ssse3(op: Ssse3, a: u64, b: u64) -> u64 {
    // 一つ目の上に二つ目を並べた 128 ビット。XMM の形の横の演算は、下の半分を一つ目の値から作る。
    let joined = u128::from(a) | (u128::from(b) << 64);
    match op {
        Ssse3::ShuffleBytes => {
            let source = a.to_le_bytes();
            u64::from_le_bytes(b.to_le_bytes().map(|pick| if pick & 0x80 == 0 { source.get(usize::from(pick & 7)).copied().absent(Absent::PastEnd, 0) } else { 0 }))
        }
        Ssse3::Horizontal(..) | Ssse3::HorizontalSaturating(_) => low(op.xmm().apply(Operands { a: joined, b: joined })),
        Ssse3::MulAddBytes | Ssse3::Sign(_) | Ssse3::MulHighRounded | Ssse3::Absolute(_) => low(op.xmm().apply(Operands { a: u128::from(a), b: u128::from(b) })),
        Ssse3::AlignRight(bytes) => {
            let both = (u128::from(a) << 64) | u128::from(b);
            low(both.checked_shr(u32::from(bytes).wrapping_mul(8)).absent(Absent::OutOfRange, 0))
        }
    }
}
