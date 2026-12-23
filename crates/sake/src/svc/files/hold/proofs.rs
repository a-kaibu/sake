//! 錠の掛け方の Kani ハーネス。対象関数と入力範囲は docs/proofs.tsv。

use super::{Hold, Usage};

/// どちらかの掛け方。
fn any_hold() -> Hold {
    if kani::any() { Hold::Shared } else { Hold::Exclusive }
}

/// 拒まれなかった使い方と錠の全てで、読み手と書き手の決まりが成り立つ: 他のハンドルが排他で持つ範囲には触れられず、共有で持たれた範囲は誰も書けない。
#[kani::proof]
#[kani::unwind(1)]
fn file_holds_refuse() {
    let (held, wanted, own): (Hold, Hold, bool) = (any_hold(), any_hold(), kani::any());
    let reads = !held.refuses_use(own, Usage::Read);
    let writes = !held.refuses_use(own, Usage::Write);
    assert_eq!(reads, held == Hold::Shared || own);
    assert_eq!(writes, held == Hold::Exclusive && own);
    // 共有の錠は、その範囲を読めるハンドルにだけ掛かる。排他の錠は、どの錠とも重ならない。
    assert_eq!(held.refuses_lock(own, wanted), wanted == Hold::Exclusive || !reads);
}
