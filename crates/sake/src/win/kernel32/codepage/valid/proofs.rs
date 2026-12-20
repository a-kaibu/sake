//! IsValidCodePage の Kani ハーネス。対象関数と入力範囲は docs/proofs.tsv。

use super::{MEASURED, measured_validity};

/// 表は番号の小さい順で重ならず、測った番号はその答えを、測っていない番号は `None` を返す。
#[kani::proof]
#[kani::unwind(40)]
fn valid_code_page_table() {
    let page: u32 = kani::any();
    let found = MEASURED.iter().position(|(measured, _)| *measured == page);
    match found {
        Some(index) => assert_eq!(measured_validity(page), MEASURED.get(index).map(|(_, valid)| *valid)),
        None => assert_eq!(measured_validity(page), None),
    }
    assert!(MEASURED.windows(2).all(|pair| matches!(pair, [(a, _), (b, _)] if a < b)));
    assert_eq!(measured_validity(932), Some(true));
    assert_eq!(measured_validity(0), Some(false));
}
