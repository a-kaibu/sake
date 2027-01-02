//! 旗の断りの証明。

use super::{Asked, Sized, effect_refusal, flag_refusal};
use crate::creation::desc::DescShape;
use crate::object::Version;

/// 旗だけの断りは、定義の無い旗と置き場所の旗の矛盾を必ず含み、7 の装置の効果の旗は受けない。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_buffer_flags() {
    let flags: u32 = kani::any();
    let shape = if kani::any() { DescShape::Short } else { DescShape::WithAlgorithm };
    let version = if kani::any() { Version::Eight } else { Version::Seven };
    let made = flag_refusal(Asked { version, shape, flags }).is_none();
    if flags & !0xFE3FF != 0 || flags & 0xC == 0xC || (flags & 0x4_0000 != 0 && flags & 0xC != 0) {
        assert!(!made);
    }
    if version == Version::Seven && flags & 0x2200 != 0 {
        assert!(!made);
    }
    if flags & !0x1_40DD == 0 && flags & 0xC != 0xC && (flags & 1 != 0 || flags & 0x50 != 0x50) {
        assert!(made);
    }
}

/// 効果の旗の無いバッファは大きさで断らず、CTRLFX の最小は 150 ミリ秒分。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_effect_sizes() {
    let (flags, bytes): (u32, u32) = (kani::any(), kani::any());
    let refusal = effect_refusal(Sized { flags, bytes, rate: 22050, align: 2 });
    if flags & 0x2200 == 0 {
        assert!(refusal.is_none());
    } else if flags & 0x200 != 0 && bytes < 6614 {
        assert!(refusal.is_some());
    } else if flags & 4 == 0 {
        assert!(refusal.is_none());
    }
}
