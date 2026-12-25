//! 装置の旗と能力の段の表。

use super::{Accepted, accepted, known_level};

/// 受ける五つの旗のどの組も作り、名のある他の旗は一つずつ理由を付けて拒み、混ざった組は測っていない。
#[test]
fn flags_are_sorted_by_name() {
    // SINGLETHREADED・PREVENT_INTERNAL_THREADING_OPTIMIZATIONS・BGRA_SUPPORT・PREVENT_ALTERING_LAYER_SETTINGS・DISABLE_GPU_TIMEOUT。
    let plain = [0x1u32, 0x8, 0x20, 0x80, 0x100];
    for pick in 0u32..32 {
        let flags = plain.iter().zip(0..).filter(|(_, bit)| pick >> bit & 1 != 0).fold(0, |all, (flag, _)| all | flag);
        assert_eq!(accepted(flags), Some(Accepted::Made), "{flags:#x}");
    }
    // DEBUG・SWITCH_TO_REF・DEBUGGABLE など、調べる層の要る旗。
    for flag in [0x2, 0x4, 0x10, 0x40, 0x200, 0x400] {
        assert_eq!((accepted(flag), accepted(flag | 1)), (Some(Accepted::Missing), None), "{flag:#x}");
    }
    assert_eq!([0x800, 0x1000, 0x2000, 0x801].map(accepted), [Some(Accepted::Unsupported), Some(Accepted::Bad), None, None]);
}

/// 能力の段は 9_1 から 11_1 までの七つ。
#[test]
fn seven_levels_are_known() {
    let known: Vec<u32> = (0..0x1_0000).filter(|level| known_level(*level)).collect();
    assert_eq!(known, [0x9100, 0x9200, 0x9300, 0xA000, 0xA100, 0xB000, 0xB100]);
}
