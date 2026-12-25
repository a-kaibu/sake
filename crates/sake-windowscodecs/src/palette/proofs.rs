//! パレットの種類の番号の性質。Windows 実機との照合は guest/wicpalette.c。

use super::{number_of, predefined_of};

/// 全ての語で: 決まったパレットは 2〜12 だけで、番号に戻る。色を渡したパレットは 0。
#[kani::proof]
#[kani::unwind(5)]
fn wic_palette_types_round_trip() {
    let number: u32 = kani::any();
    match predefined_of(number) {
        Some(kind) => assert_eq!(number_of(Some(kind)), number),
        None => assert!(number < 2 || number > 12),
    }
    assert_eq!(number_of(None), 0);
}
