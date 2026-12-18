//! 速い経路の表 (kome の `SoftTlb`) の配置。翻訳したブロックはこの表を直に引き、メモリ (sake の mem) が
//! 表を書く。

/// 速い経路の表 (kome の `SoftTlb`) の項目の数。ブロックは頁の番号の下位 10 ビットで項目を選ぶ。
pub const TLB_SLOTS: u32 = 1024;
/// 速い経路の表の一項目のバイト数 (読み出しの頁、書き込みの頁、位置の差の三語)。
pub const TLB_ENTRY_BYTES: u32 = 12;
const _: () = assert!(TLB_SLOTS.is_power_of_two(), "項目は頁の番号の下位のビットで選ぶ");
/// 表の語の数 (一語 4 バイト)。
pub const TLB_WORDS: usize = 3072;
const _: () = assert!(TLB_SLOTS * TLB_ENTRY_BYTES == 12288 && TLB_WORDS * 4 == 12288, "項目の数 × 項目のバイト数");
/// 表の中の、読めない・書けない頁の印 (頁の先頭の番地は頁の大きさの倍数なので、決して一致しない)。
pub const TLB_NEVER: u32 = 1;
