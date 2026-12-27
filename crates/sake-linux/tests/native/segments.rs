//! 記述子とセグメント。

use proptest::prelude::*;
use sake_core::exec::Reference;
use sake_testkit::linux;
use crate::place;
use crate::on_sake::jit;
use crate::real::Finish;

/// 記述子とセグメントレジスタの操作の並び (guest/linux/segment.c)。
fn segment_operations() -> impl Strategy<Value = Vec<[u32; 6]>> {
    let entry = prop_oneof![6 => 12u32..15, 4 => Just(u32::MAX), 1 => prop::sample::select(vec![0, 6, 11, 15, 16, 0x8000_0000])];
    // スレッドの記述子 (12 から 14) は特権 3 で指す。他の特権のセレクタは、記述子を替えたときに Linux が読み直さず、
    // 次にスレッドが切り替わった時に読み直すので、答えが時機で変わる。替えない場合は、下の決まった並びが見る。
    let selector = prop_oneof![8 => prop::sample::select(vec![0x63u32, 0x6B, 0x73]), 3 => Just(0u32), 2 => prop::sample::select(vec![0x2Bu32, 0x28]), 1 => (4u32..0x100).prop_map(|selector| if (12..15).contains(&(selector >> 3)) { selector | 3 } else { selector })];
    // 32 ビット・ページで数える・使える (C のランタイムの旗) を多く、他は旗の全ての組。
    let flags = prop_oneof![8 => Just(0x51u32), 2 => Just(0x11u32), 1 => Just(0x28u32), 1 => Just(0u32), 2 => 0u32..0x100, 1 => any::<u32>()];
    let limit = prop_oneof![8 => Just(0xF_FFFFu32), 1 => Just(0u32), 1 => any::<u32>()];
    let offset = (0u32..32).prop_map(|word| word.wrapping_mul(4));
    let operation = prop_oneof![
        5 => (entry.clone(), offset.clone(), limit, flags).prop_map(|(entry, base, limit, flags)| [0, entry, base, limit, flags, 0]),
        1 => (entry.clone(), prop::sample::select(vec![0x28u32, 0, 0x51, 0xA8])).prop_map(|(entry, flags)| [0, entry, 0, if flags == 0x51 { 0xF_FFFF } else { 0 }, flags, 1]),
        2 => entry.prop_map(|entry| [1, entry, 0, 0, 0, 0]),
        4 => (2u32..4, selector.clone()).prop_map(|(kind, selector)| [kind, selector, 0, 0, 0, 0]),
        1 => (4u32..7, prop_oneof![4 => Just(0x2Bu32), 1 => selector]).prop_map(|(kind, selector)| [kind, selector, 0, 0, 0, 0]),
        3 => (7u32..9, offset.clone()).prop_map(|(kind, offset)| [kind, offset, 0, 0, 0, 0]),
        1 => Just([9u32, 0, 0, 0, 0, 0]),
        1 => (offset.clone(), any::<u32>()).prop_map(|(offset, value)| [10, offset, value, 0, 0, 0]),
        1 => offset.prop_map(|offset| [11, offset, 0, 0, 0, 0]),
        1 => (0u32..2, prop::sample::select(vec![0u32, 0xFFFF_F000])).prop_map(|(which, at)| [12, which, at, 0, 0, 0]),
    ];
    prop::collection::vec(operation, 1..24)
}

/// 特権の付いた空のセレクタ (1 から 3) は、カーネルから IRET で戻ると 0 になる。Intel の SDM が決める動きなので、Intel の機械でだけ照合する
/// (sake の答えは tests/run.rs がどの機械でも確かめる)。
#[test]
fn empty_selectors_are_cleared_like_an_intel_cpu() {
    if !std::fs::read_to_string("/proc/cpuinfo").unwrap().contains("GenuineIntel") {
        return;
    }
    let guest = place(linux::SEGMENT).unwrap();
    for empty in 1u32..4 {
        for register in [2u32, 3] {
            let operations = [[register, empty, 0, 0, 0, 0], [1, 12, 0, 0, 0, 0]];
            let input: Vec<u8> = operations.iter().flatten().flat_map(|word| word.to_le_bytes()).collect();
            guest.compare(&[], &input).unwrap();
        }
    }
}

/// 記述子の答え、セレクタの値、セグメントを通した読み書きと #GP が、本物の Linux と CPU の通り。
#[test]
fn thread_areas_match_linux() {
    let guest = place(linux::SEGMENT).unwrap();
    // C のランタイムが始めにすること: 空きを選ばせ、GS で指して読む。
    let runtime = [[0, u32::MAX, 8, 0xF_FFFF, 0x51, 0], [3, 0x63, 0, 0, 0, 0], [8, 4, 0, 0, 0, 0], [0, 12, 16, 0xF_FFFF, 0x51, 0], [8, 4, 0, 0, 0, 0], [3, 0x60, 0, 0, 0, 0], [8, 8, 0, 0, 0, 0], [3, 0x63, 0, 0, 0, 0], [0, 12, 0, 0, 0x28, 1]];
    let input: Vec<u8> = runtime.iter().flatten().flat_map(|word| word.to_le_bytes()).collect();
    let seen = guest.compare(&[], &input).unwrap();
    let read: Vec<&str> = seen.out.lines().filter(|line| line.starts_with("gs ")).collect();
    assert_eq!(read, ["gs 00001003", "gs 00001005", "gs 00001006"]);
    proptest!(ProptestConfig::with_cases(400), |(operations in segment_operations())| {
        let input: Vec<u8> = operations.iter().flatten().flat_map(|word| word.to_le_bytes()).collect();
        let (wanted, identity) = guest.native(&[], &input).unwrap();
        let seen = guest.sake(Reference, identity, &[], &input).unwrap();
        // 番地の全てを同じに読み書きできないセグメントは、扱わないと言って止まる (数え過ぎれば proptest が失敗する)。
        prop_assume!(!matches!(&seen.end, Finish::Other(what) if what.contains("Segment")));
        prop_assert_eq!(&seen, &wanted);
        prop_assert_eq!(&guest.sake(jit().unwrap(), identity, &[], &input).unwrap(), &wanted);
    });
}
