//! DirectWrite の書体の番号と表とファイルの鍵の規則。ゲストの読み書きとオブジェクトの表は範囲外。

use crate::face::{lent_table};
use crate::object::{Lent};
use sake::guest::le_bytes;

/// 渡した表は名前だけで見つかり、見つかるのは名前の同じ表。
#[kani::proof]
#[kani::unwind(4)]
fn dwrite_lent_tables() {
    let tables: [Lent; 3] = core::array::from_fn(|_| Lent { tag: kani::any(), base: kani::any(), size: kani::any() });
    let tag: u32 = kani::any();
    match lent_table(&tables, tag) {
        Some(found) => assert!(found.tag == tag && tables.contains(&found)),
        None => assert!(tables.iter().all(|known| known.tag != tag)),
    }
}

/// 寸法の 10 語は、順のまま、語ごとに下のバイトが先。
#[kani::proof]
#[kani::unwind(11)]
fn dwrite_design_words() {
    let metrics: [u16; 10] = kani::any();
    let bytes = le_bytes(&metrics);
    assert_eq!(bytes.len(), 20);
    let at: usize = kani::any();
    kani::assume(at < metrics.len());
    assert_eq!([bytes[2 * at], bytes[2 * at + 1]], metrics[at].to_le_bytes());
}
