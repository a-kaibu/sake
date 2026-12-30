//! 速い経路の表 (kome の `SoftTlb`) の配置。翻訳したブロックはこの表を直に引き、メモリ (sake の mem) が
//! 表を書く。

/// 速い経路の表 (kome の `SoftTlb`) の項目の数。ブロックは頁の番号の下位 12 ビットで項目を選ぶ。
///
/// 番地の差がこの数の頁の倍数 (16 MiB の倍数) の二つの頁は同じ項目を奪い合う。1024 項目 (4 MiB) では、体験版 a3fd の
/// 画像の写しが 8 MiB 離れた元と先を一要素ごとに奪い合い、6 億命令のうち 3 千万回のアクセスが遅い経路を通っていた。
pub const TLB_SLOTS: u32 = 4096;
/// 速い経路の表の一項目のバイト数 (読み出しの頁、書き込みの頁、位置の差の三語)。
pub const TLB_ENTRY_BYTES: u32 = 12;
const _: () = assert!(TLB_SLOTS.is_power_of_two(), "項目は頁の番号の下位のビットで選ぶ");
const _: () = assert!(TLB_SLOTS * crate::PAGE >= 16 << 20, "16 MiB 未満だけ離れた二つの頁が項目を奪い合わない");
/// 64 ビットの番地の表 (kome の `SoftTlb<u64>`) の一項目のバイト数 (同じ三語が 8 バイトずつ)。
pub const WIDE_ENTRY_BYTES: u32 = 24;
/// 64 ビットの番地の表の、u64 の語の数。
pub const WIDE_TABLE_WORDS: usize = 4096 * 3;
const _: () = assert!(TLB_SLOTS * WIDE_ENTRY_BYTES == 98304 && WIDE_TABLE_WORDS * 8 == 98304, "項目の数 × 項目のバイト数");
/// 表の語の数 (一語 4 バイト)。
pub const TLB_WORDS: usize = 12288;
const _: () = assert!(TLB_SLOTS * TLB_ENTRY_BYTES == 49152 && TLB_WORDS * 4 == 49152, "項目の数 × 項目のバイト数");
/// 表の中の、読めない・書けない頁の印 (頁の先頭の番地は頁の大きさの倍数なので、決して一致しない)。
pub const TLB_NEVER: u32 = 1;
