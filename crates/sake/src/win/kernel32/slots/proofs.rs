//! TLS の欄の置き場の Kani ハーネス。対象関数と入力範囲は docs/proofs.tsv。

use super::{ALL, Cell, DIRECT, TEB_TLS_SLOTS, TEB64_TLS_EXPANSION, TEB64_TLS_SLOTS, cell};
use crate::guest::Va;
use crate::win::win64::{EXPANSION_AT, EXPANSION_LEN};
use crate::win::word::Word;

/// 追加の欄の位置は、32 ビットなら一つの頁、x64 ならスレッド環境の後ろの置き場 (1024 個) に収まる。
/// 直接の欄はスレッド環境の 0xE10 (TEB64 は 0x1480) からの 64 語で、x64 では TlsExpansionSlots にも置き場にもかからない。
#[kani::proof]
#[kani::unwind(1)]
fn tls_expansion_cells() {
    let teb: u32 = kani::any();
    let index: u32 = kani::any();
    let word: Word = kani::any();
    let (slots, len, room) = match word {
        Word::Narrow => (TEB_TLS_SLOTS, 4, 4096),
        Word::Wide => (TEB64_TLS_SLOTS, 8, EXPANSION_LEN),
    };
    match cell(word, Va::new(teb), index) {
        Some(Cell::Direct(at)) => {
            assert!(index < DIRECT);
            assert!(TEB64_TLS_SLOTS + DIRECT * 8 <= TEB64_TLS_EXPANSION && TEB64_TLS_EXPANSION + 8 <= EXPANSION_AT);
            assert_eq!(at.get(), teb.wrapping_add(slots).wrapping_add(index * len));
        }
        Some(Cell::Expansion(offset)) => {
            assert!((DIRECT..ALL).contains(&index));
            assert_eq!(offset, (index - DIRECT) * len);
            assert!(offset + len <= room);
        }
        None => assert!(index >= ALL),
    }
}
