//! CPUID の署名の読み方の証明。

use super::level_and_revision;

/// 範囲: level_and_revision の全 u32 の CPUID 署名。系列とモデル・ステッピングの組み立て。
#[kani::proof]
#[kani::unwind(1)]
fn processor_level_revision() {
    let signature: u32 = kani::any();
    let (level, revision) = level_and_revision(signature);
    let base_family = (signature >> 8) & 0xF;
    let extended = if base_family == 0xF { (signature >> 20) & 0xFF } else { 0 };
    assert_eq!(u32::from(level), base_family + extended);
    let model = ((signature >> 4) & 0xF) | if base_family == 6 || base_family == 0xF { ((signature >> 16) & 0xF) << 4 } else { 0 };
    assert_eq!(u32::from(revision), (model << 8) | (signature & 0xF));
}
