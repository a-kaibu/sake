//! ole32 の実装の Kani ハーネス。対象の関数と入力の範囲は docs/proofs.tsv。

use super::com::{Released, released};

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
