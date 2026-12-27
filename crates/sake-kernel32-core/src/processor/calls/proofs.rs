//! 処理器の問い合わせの性質。Windows 実機との照合は guest/sysmisc.c・guest/numaspin.c の縦断試験。

use sake_winapi::word::Word;

use super::numa::{group_affinity, node_mask};
use super::system::{View, count_in, view_fields};
use super::wow64::Target;
use super::CORES;
use crate::processor::MASK;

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
        assert_eq!(counted, Some(CORES));
    } else {
        assert_eq!(counted, None);
    }
}

/// IsWow64Process は自分のプロセスに 1、NULL のハンドルに 0 を書く。どちらの問いも。
#[kani::proof]
#[kani::unwind(1)]
fn processor_wow64_answer() {
    let target = if kani::any() { Target::Own } else { Target::Null };
    match target {
        Target::Own => assert_eq!(target.wow64(), 1),
        Target::Null => assert_eq!(target.wow64(), 0),
    }
}

/// NUMA のノードは 0 の 1 個で、マスクはシステムの親和性のマスク。
#[kani::proof]
#[kani::unwind(1)]
fn processor_node_mask() {
    let node: u16 = kani::any();
    let mask = node_mask(node);
    assert_eq!(mask.is_some(), node == 0);
    if let Some(mask) = mask {
        assert_eq!(mask, MASK);
    }
}

/// GROUP_AFFINITY は先頭がマスクで、残り (組 0 と予約) は 0。
#[kani::proof]
#[kani::unwind(20)]
fn processor_group_affinity() {
    let mask: u32 = kani::any();
    let word = if kani::any() { Word::Narrow } else { Word::Wide };
    let bytes = group_affinity(word, mask);
    assert_eq!(bytes.len(), if word == Word::Narrow { 12 } else { 16 });
    assert_eq!(bytes[..4], mask.to_le_bytes());
    assert!(bytes[4..].iter().all(|&byte| byte == 0));
}
