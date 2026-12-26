//! IsProcessorFeaturePresent の番号の答え (`present`) と GetSystemInfo の系列とリビジョン
//! (`level_and_revision`) の性質。CPU に依るビットの値そのものと Windows 実機との照合は guest/cpufeature.c・
//! guest/sysmisc.c の縦断試験。

use super::{count_in, Feature, View, Wow64Target, bit, level_and_revision, present, view_fields, wow64_answer};
use sake::win::word::Word;

/// 範囲: present の全 u32 の番号と bit の全ての語と位置。CPU に依らない番号 9・11・12・23 と 64 以上の答え。
#[kani::proof]
#[kani::unwind(2)]
fn processor_feature_rules() {
    let feature: u32 = kani::any();
    let answer = present(Feature(feature));
    // 測った CPU に依らない番号と、表の外。
    if feature >= 64 || feature == 11 {
        assert!(!answer);
    }
    if feature == 9 || feature == 12 || feature == 23 {
        assert!(answer);
    }
    let (value, at): (u32, u32) = (kani::any(), kani::any());
    assert_eq!(bit(value, at), at < 32 && (value >> (at & 31)) & 1 == 1);
}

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

/// GetSystemInfo は x86・0x7FFEFFFF・586、GetNativeSystemInfo は AMD64・0xFFFEFFFF・8664。どちらの見る側も。
#[kani::proof]
#[kani::unwind(1)]
fn processor_view_fields() {
    let view = if kani::any() { View::Wow } else { View::Native };
    let (architecture, maximum, processor_type) = view_fields(view);
    match view {
        View::Wow => assert!(architecture == 0 && maximum == 0x7FFE_FFFF && processor_type == 586),
        View::Native => assert!(architecture == 9 && maximum == 0xFFFE_FFFF && processor_type == 8664),
    }
}

/// CPU の組は 1 つで、組 0 と全ての組だけが 4 つの CPU を持つ。
#[kani::proof]
#[kani::unwind(1)]
fn processor_group_count_of() {
    let group: u32 = kani::any();
    let counted = count_in(group);
    if group & 0xFFFF == 0 || group & 0xFFFF == 0xFFFF {
        assert_eq!(counted, Some(4));
    } else {
        assert_eq!(counted, None);
    }
}

/// IsWow64Process は自分のプロセスに 1、NULL のハンドルに 0 を書く。どちらの問いも。
#[kani::proof]
#[kani::unwind(1)]
fn processor_wow64_answer() {
    let target = if kani::any() { Wow64Target::Own } else { Wow64Target::Null };
    let answer = wow64_answer(target);
    match target {
        Wow64Target::Own => assert_eq!(answer, 1),
        Wow64Target::Null => assert_eq!(answer, 0),
    }
}

/// NUMA のノードは 0 の 1 個で、マスクはシステムの親和性のマスク。
#[kani::proof]
#[kani::unwind(1)]
fn processor_node_mask() {
    let node: u16 = kani::any();
    let mask = super::numa::node_mask(node);
    assert_eq!(mask.is_some(), node == 0);
    if let Some(mask) = mask {
        assert_eq!(mask, sake::win::kernel32::affinity::PROCESSORS);
    }
}

/// GROUP_AFFINITY は先頭がマスクで、残り (組 0 と予約) は 0。
#[kani::proof]
#[kani::unwind(20)]
fn processor_group_affinity() {
    let mask: u32 = kani::any();
    let word = if kani::any() { Word::Narrow } else { Word::Wide };
    let bytes = super::numa::group_affinity(word, mask);
    assert_eq!(bytes.len(), if word == Word::Narrow { 12 } else { 16 });
    assert_eq!(bytes[..4], mask.to_le_bytes());
    assert!(bytes[4..].iter().all(|&byte| byte == 0));
}
