//! ゲストのメモリの約束: 頁の大きさ、ゲストのメモリの内容を置く領域、頁の世代と速い経路の表。
//!
//! 実行時 (sake) と翻訳器 (sake-wasm) が共に使う。どちらにも依存しないので、実行時は翻訳器を知らずに
//! メモリを実装でき、翻訳器は実行時を知らずにメモリを読む。頁の大きさはここだけで決める (sake-lint の
//! 規則 page-size)。

pub mod backing;
pub mod region;
pub mod tlb;

/// 頁の大きさのビット数。
pub const PAGE_BITS: u32 = 12;
/// 頁の大きさ (バイト)。
pub const PAGE: u32 = 1 << PAGE_BITS;
const _: () = assert!(PAGE == 0x1000, "x86 の頁は 4 KiB");
