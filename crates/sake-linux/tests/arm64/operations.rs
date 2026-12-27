//! 無作為な操作の並び。

use proptest::prelude::*;
use sake_process::space::PAGE_BYTES;

pub(super) fn words(operations: &[impl AsRef<[u64]>]) -> Vec<u8> {
    operations.iter().flat_map(|operation| operation.as_ref().iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>()).collect()
}

pub(super) const PAGE: u64 = PAGE_BYTES;
/// 利用者の番地の終わり、mmap の下へ向かう始まり、ゲストの実行ファイルの置かれる範囲。
pub(super) const END: u64 = 1 << 48;
pub(super) const BASE: u64 = END - (128 << 20);
pub(super) const IMAGE: std::ops::Range<u64> = 0x20_0000..0x27_0000;
pub(super) const HUGE: u64 = 2 << 20;

/// `count` ページの長さ。
pub(super) const fn pages(count: u64) -> u64 {
    PAGE.wrapping_mul(count)
}

/// メモリの操作の並び (guest/linux/memory.c)。番地は、互いに重なりやすい所を選ぶ。
pub(super) fn memory_operations() -> impl Strategy<Value = Vec<[u64; 6]>> {
    let tagged = prop_oneof![12 => Just(0u64), 1 => 1u64..128];
    let address = (prop_oneof![
        6 => (0u64..24).prop_map(|page| pages(page).wrapping_add(0x5000_0000_0000)),
        4 => (1u64..40).prop_map(|page| BASE.wrapping_sub(pages(page))),
        2 => (1u64..5).prop_map(|page| BASE.wrapping_sub(HUGE.wrapping_mul(page))),
        1 => Just(0u64),
        2 => prop::sample::select(vec![0x1000, 0x7000, 0x8000, 0x1_0000, 0x5000_0000_0123, END - PAGE, END, END + PAGE, 1 << 55, 0xFFFF_0000_0000_0000, u64::MAX - 0xFFF, u64::MAX, IMAGE.start, IMAGE.end]),
        1 => (0u64..64).prop_map(|page| END.wrapping_sub(pages(page))),
    ], tagged).prop_map(|(at, tag)| if at < END { at | tag << 56 } else { at });
    let len = prop_oneof![
        6 => 1u64..0x6000,
        4 => (1u64..8).prop_map(pages),
        2 => (1u64..4).prop_map(|page| HUGE.wrapping_mul(page)),
        1 => Just(0u64),
        1 => prop::sample::select(vec![0x4000_0000, END, END - PAGE, 1 << 33, 1 << 40, 1 << 55, u64::MAX - 0xFFE, u64::MAX - 0xFFF, u64::MAX]),
    ];
    // 実行だけの権限 (4) は、読めなくする CPU とそうでない CPU がある。16 と 32 (BTI と MTE) も CPU で違う。
    let bits = prop_oneof![12 => 0u64..16, 1 => prop::sample::select(vec![1u64 << 32 | 1, 0x40, 1 << 63])].prop_map(|bits| if bits & 7 == 4 { bits | 1 } else { bits });
    let flags = prop_oneof![
        6 => Just(0x22u64),
        2 => Just(0x21u64),
        4 => Just(0x32u64),
        3 => Just(0x10_0022u64),
        1 => prop::sample::select(vec![0x20, 0x23, 0x2F, 0x30, 0x2, 0x1, 0x12, 0x4022, 0x8022, 0x2_0022, 1 << 32 | 0x22]),
    ];
    let file = prop_oneof![6 => Just(u64::MAX), 1 => 0u64..4, 1 => Just(1u64 << 32)];
    let operation = prop_oneof![
        5 => (address.clone(), len.clone(), bits.clone(), flags, file).prop_map(|(at, len, bits, flags, file)| {
            // パイプの、実行できる対応づけと MAP_SHARED_VALIDATE は、Linux の版で答えが違う (sake は扱わない使い方として止める)。
            let anonymous = flags & 0x20 != 0;
            let flags = if !anonymous && flags & 0xF == 3 { flags & !1 } else { flags };
            // ゲスト自身とスタックを置き換えない。
            let replaces = flags & 0x10 != 0 && (at < IMAGE.end && at.saturating_add(len) > IMAGE.start || at > END - (1 << 20) && at < END);
            let flags = if replaces { flags & !0x10 } else { flags };
            [0, at, len, if anonymous { bits } else { bits & !4 }, flags, file]
        }),
        3 => (address.clone(), len.clone()).prop_map(|(at, len)| [1, at & !0xFFF | at & 0x100, len, 0, 0, 0]),
        3 => (address.clone(), len, prop_oneof![9 => bits, 1 => Just(0x300_0001u64)]).prop_map(|(at, len, bits)| [2, at, len, bits, 0, 0]),
        2 => prop_oneof![9 => 0u64..0x8000, 1 => 0u64..1 << 30, 1 => prop::sample::select(vec![1u64 << 33, 1 << 40, 1 << 47])].prop_map(|by| [3, by, 0, 0, 0, 0]),
        3 => address.clone().prop_map(|at| [4, at, 0, 0, 0, 0]),
        3 => address.prop_map(|at| [if IMAGE.contains(&at) || (END - (1 << 20)..END).contains(&at) { 4 } else { 5 }, at, 0, 0, 0, 0]),
    ];
    prop::collection::vec(operation, 1..32)
}

/// シグナルの設定と ppoll の操作の並び (guest/linux/signal.c)。
pub(super) fn signal_operations() -> impl Strategy<Value = Vec<[u64; 10]>> {
    let signal = prop_oneof![6 => prop::sample::select(vec![11u64, 13]), 3 => 0u64..68, 1 => any::<u64>()];
    let place = || prop_oneof![4 => Just(0u64), 6 => 1u64..3, 1 => 3u64..5];
    let len = || prop_oneof![9 => Just(8u64), 1 => prop::sample::select(vec![0u64, 4, 16, u64::MAX, 1 << 32 | 8])];
    let word = || prop_oneof![3 => 0u64..3, 2 => any::<u64>(), 1 => prop::sample::select(vec![1u64 << 10, 0x0400_0000, 0x1400_0000, 0x1C00_0004, 1 << 31, 1 << 31 | 1, 1 << 31 | 2, 1 << 32])];
    let size = prop_oneof![3 => Just(8192u64), 2 => 5112u64..5128, 1 => 2040u64..2056, 1 => any::<u64>()];
    let start = prop_oneof![2 => Just(u64::MAX), 1 => any::<u64>(), 1 => Just(0u64)];
    let descriptor = || prop_oneof![6 => 0u64..3, 1 => 3u64..90, 1 => Just(u64::MAX)];
    let events = || prop_oneof![2 => Just(0u64), 2 => Just(1u64), 2 => Just(4u64), 2 => 0u64..0x1_0000];
    let operation = prop_oneof![
        4 => (signal, place(), place(), [word(), word(), word(), word()], len()).prop_map(|(signal, new, old, [a, b, c, d], len)| [0, signal, new, old, a, b, c, d, 0, len]),
        3 => (prop_oneof![9 => 0u64..3, 1 => any::<u64>()], place(), place(), word(), len()).prop_map(|(how, new, old, mask, len)| [1, how, new, old, mask, 0, 0, 0, 0, len]),
        3 => (place(), place(), start, word(), size).prop_map(|(new, old, start, flags, size)| [2, 0, new, old, start, flags, size, 0, 0, 0]),
        3 => (prop_oneof![8 => 0u64..4, 1 => 1023u64..1027, 1 => any::<u64>()], prop_oneof![9 => Just(0u64), 1 => 3u64..5], (descriptor(), events(), descriptor(), events()), 0u64..3)
            .prop_map(|(count, new, (a, b, c, d), timeout)| [3, count, new, 0, a, b, c, d, 0, timeout]),
        1 => Just([4u64, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
    ];
    prop::collection::vec(operation, 1..16)
}
