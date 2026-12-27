//! メモリの呼び出しと対応づけ。

use proptest::prelude::*;
use sake_core::exec::Reference;
use sake_testkit::linux;
use crate::place;
use crate::real::Finish;

/// `base` から `count` ページ上。
const fn page_after(base: u32, count: u32) -> u32 {
    base.saturating_add(count.saturating_mul(sake_mem::guest::PAGE))
}

/// `base` から `count` ページ下。
const fn page_before(base: u32, count: u32) -> u32 {
    base.saturating_sub(count.saturating_mul(sake_mem::guest::PAGE))
}

/// ゲストの実行ファイルが置かれる番地 (guest/linux のリンクの既定) と、memory.c の実行ファイルの終わり。
const IMAGE: u32 = 0x0040_0000;

const IMAGE_END: u32 = page_after(IMAGE, 3);

/// `at` から `len` バイトの固定の対応づけ (MAP_FIXED) が、ゲスト自身を置き換えるか。置き換えたゲストは残りの操作を行わず、
/// 0 のページや操作の並びそのものを命令として実行する (数 GiB の 0 なら終わらない)。その動きは `a_guest_that_maps_zeros_over_itself_ends_like_linux` が見る。
const fn replaces_guest(at: u32, len: u32, flags: u32) -> bool {
    flags & 0x10 != 0 && at < IMAGE_END && at.saturating_add(len) > IMAGE
}

/// メモリの操作の並び (guest/linux/memory.c)。番地は、互いに重なりやすい所を選ぶ。
fn operations() -> impl Strategy<Value = Vec<[u32; 6]>> {
    let address = prop_oneof![
        6 => (0u32..24).prop_map(|page| page_after(0x5000_0000, page)),
        4 => (1u32..40).prop_map(|page| page_before(0xF7FF_E000, page)),
        1 => Just(0u32),
        1 => prop::sample::select(vec![0x1000, 0xF000, 0x1_0000, 0x5000_0123, 0xFFFF_D000, 0xFFFF_E000, 0xFFFF_F000, IMAGE, page_after(IMAGE, 1), page_after(IMAGE, 2), 0xFFFF_FFFF]),
        1 => (0u32..64).prop_map(|page| page_before(0xFFFF_E000, page)),
    ];
    let len = prop_oneof![6 => 1u32..0x6000, 4 => (1u32..8).prop_map(|page| page_after(0, page)), 1 => Just(0u32), 1 => prop::sample::select(vec![0x7000_0000, 0xE000_0000, 0xFFFF_E000, 0xFFFF_F001, u32::MAX])];
    // 実行だけの権限 (4) は、保護キー (PKU) のある CPU の Linux だけが本当に読めなくする。sake の CPU に PKU は無い。
    let bits = prop_oneof![8 => 0u32..8, 1 => 8u32..32].prop_map(|bits| if bits & 7 == 4 { bits | 1 } else { bits });
    let flags = prop_oneof![
        6 => Just(0x22u32),
        2 => Just(0x21u32),
        4 => Just(0x32u32),
        3 => Just(0x10_0022u32),
        1 => prop::sample::select(vec![0x20, 0x23, 0x2F, 0x30, 0x2, 0x1, 0x12, 0x4022, 0x8022, 0x2_0022]),
    ];
    let file = prop_oneof![6 => Just(u32::MAX), 1 => 0u32..4];
    let operation = prop_oneof![
        5 => (address.clone(), len.clone(), bits.clone(), flags, file).prop_map(|(at, len, bits, flags, file)| {
            // パイプの、実行できる対応づけと MAP_SHARED_VALIDATE は、Linux の版で答えが違う (sake は扱わない使い方として止める)。
            let anonymous = flags & 0x20 != 0;
            let flags = if !anonymous && flags & 0xF == 3 { flags & !1 } else { flags };
            let flags = if replaces_guest(at, len, flags) { flags & !0x10 } else { flags };
            [0, at, len, if anonymous { bits } else { bits & !4 }, flags, file]
        }),
        3 => (address.clone(), len.clone()).prop_map(|(at, len)| [1, at & !0xFFF | at & 0x100, len, 0, 0, 0]),
        3 => (address.clone(), len, bits).prop_map(|(at, len, bits)| [2, at, len, bits, 0, 0]),
        2 => prop_oneof![9 => 0u32..0x8000, 1 => any::<u32>()].prop_map(|by| [3, by, 0, 0, 0, 0]),
        3 => address.clone().prop_map(|at| [4, at, 0, 0, 0, 0]),
        // 書けるかは uname の答えを書かせて見る。その中身 (Linux の版) は機械ごとに違うので、ゲスト自身の文字列と命令には書かせず、読めるかを見る。
        3 => address.prop_map(|at| [if (IMAGE..IMAGE_END).contains(&at) { 4 } else { 5 }, at, 0, 0, 0, 0]),
    ];
    prop::collection::vec(operation, 1..64)
}

/// ファイルの mmap (MAP_PRIVATE) の内容と失敗、ファイルの終わりより後に触れた終わり方は、本物と同じ。
#[test]
fn file_mappings_match_linux() {
    let guest = place(linux::MAPPED).unwrap();
    let (wanted, identity) = guest.native(&[], b"").unwrap();
    let seen = guest.sake(Reference, identity, &[], b"").unwrap();
    assert_eq!(seen, wanted);
}

/// brk で広げた範囲を munmap で丸ごと外した後は、その中へ縮められない。
#[test]
fn a_break_cannot_shrink_into_what_was_unmapped() {
    let guests = [place(linux::MEMORY).unwrap(), place(linux::MEMORY_UNMARKED).unwrap()];
    let operations: [[u32; 6]; 3] = [[3, 0x97FB_D001, 0, 0, 0, 0], [1, 0x5000_0000, 0x7000_0000, 0, 0, 0], [3, 0x4FBF_C001, 0, 0, 0, 0]];
    let input: Vec<u8> = operations.iter().flatten().flat_map(|word| word.to_le_bytes()).collect();
    for guest in &guests {
        let (wanted, identity) = guest.native(&[], &input).unwrap();
        assert_eq!(guest.sake(Reference, identity, &[], &input).unwrap(), wanted);
    }
}

#[test]
fn memory_calls_match_linux() {
    let guests = [place(linux::MEMORY).unwrap(), place(linux::MEMORY_UNMARKED).unwrap()];
    proptest!(ProptestConfig::with_cases(300), |(operations in operations(), which in 0usize..2)| {
        let input: Vec<u8> = operations.iter().flatten().flat_map(|word| word.to_le_bytes()).collect();
        let (wanted, identity) = guests[which].native(&[], &input).unwrap();
        let seen = guests[which].sake(Reference, identity, &[], &input).unwrap();
        prop_assert_eq!(seen, wanted);
    });
}

#[test]
fn a_guest_that_maps_zeros_over_itself_ends_like_linux() {
    let whole = [0, IMAGE, IMAGE_END - IMAGE + sake_mem::guest::PAGE, 7, 0x32, u32::MAX];
    let input: Vec<u8> = whole.iter().flat_map(|word| word.to_le_bytes()).collect();
    for exe in [linux::MEMORY, linux::MEMORY_UNMARKED] {
        assert_eq!(place(exe).unwrap().compare(&[], &input).unwrap().end, Finish::Signaled(11));
    }
}
