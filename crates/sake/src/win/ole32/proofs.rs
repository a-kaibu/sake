//! ole32 の実装の Kani ハーネス。対象の関数と入力の範囲は docs/proofs.tsv。

use super::com::{Released, added, released};

/// IUnknown::Release の参照の数え方: 任意の u32 の参照の数で、0 は拒み、1 は最後、他は一つ減らした残り。
#[kani::proof]
#[kani::unwind(1)]
fn ole_release_count() {
    let refs: u32 = kani::any();
    match released(refs) {
        None => assert_eq!(refs, 0),
        Some(Released::Last) => assert_eq!(refs, 1),
        Some(Released::Left(left)) => {
            assert!(refs >= 2);
            assert_eq!(left.get(), refs - 1);
        }
    }
}

/// IUnknown::AddRef の数え方: 任意の u32 の参照の数で、上限だけを拒み、足した一つを放すと元の数に戻る。
#[kani::proof]
#[kani::unwind(1)]
fn ole_reference_added() {
    let refs: u32 = kani::any();
    match added(refs) {
        None => assert_eq!(refs, u32::MAX),
        Some(more) => match released(more) {
            Some(Released::Left(left)) => assert_eq!(left.get(), refs),
            Some(Released::Last) => assert_eq!(refs, 0),
            None => unreachable!(),
        },
    }
}
