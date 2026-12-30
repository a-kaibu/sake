//! DirectWrite の値の範囲・準備の順・地域の名前の規則。ゲストの読み書きとオブジェクトの表は範囲外。

use super::real;
use super::text::measured;
use sake::win::Reply;

/// ST(0) の答え。
fn for_single(reply: Reply, bits: u32) {
    assert!(matches!(reply, Reply::ReturnSingle(given) if given == bits));
    std::mem::forget(reply);
}

/// EAX の答え。
fn for_number(reply: Reply, number: u32) {
    assert!(matches!(reply, Reply::Return(given) if given == number));
    std::mem::forget(reply);
}

/// 名前の長さは、32 ビットに収まる全ての数でそのまま。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_name_lengths() {
    let length: usize = kani::any();
    let given = measured(length);
    assert_eq!(given.as_ref().ok().copied(), u32::try_from(length).ok());
    std::mem::forget(given);
}
