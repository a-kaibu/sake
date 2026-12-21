//! TLS の欄の置き場の Kani ハーネス。対象関数と入力範囲は docs/proofs.tsv。

use super::{ALL, Cell, DIRECT, TEB_TLS_SLOTS, cell};
use crate::guest::Va;

/// TlsExpand (sake の口) が受け付ける番号は追加の欄の番号だけで、その位置は一つの頁 (1024 個) に収まる。
/// 直接の欄はスレッド環境の 0xE10 からの 64 語。
#[kani::proof]
#[kani::unwind(1)]
fn tls_expansion_cells() {
    let teb: u32 = kani::any();
    let index: u32 = kani::any();
    match cell(Va::new(teb), index) {
        Some(Cell::Direct(at)) => {
            assert!(index < DIRECT);
            assert_eq!(at.get(), teb.wrapping_add(TEB_TLS_SLOTS).wrapping_add(index * 4));
        }
        Some(Cell::Expansion(offset)) => {
            assert!((DIRECT..ALL).contains(&index));
            assert_eq!(offset, (index - DIRECT) * 4);
            assert!(offset < 4096);
        }
        None => assert!(index >= ALL),
    }
}
