//! 変化の通知の種類の組と、要求の数の性質。Windows との照合は guest/chgkinds.c・guest/chgnotif.c の縦断試験。

use super::{Kinds, Requests};

/// フィルタは知っている種類の空でない組だけを通し、和・条件・重なりはビットの演算と同じ。
#[kani::proof]
#[kani::unwind(1)]
fn watch_kinds() {
    let bits: u32 = kani::any();
    let other: u32 = kani::any();
    match Kinds::of_filter(bits) {
        Some(kinds) => {
            assert!(bits != 0 && bits <= 0x1F);
            assert_eq!(kinds, Kinds(bits));
        }
        None => assert!(bits == 0 || bits > 0x1F),
    }
    let (a, b) = (Kinds(bits), Kinds(other));
    assert_eq!(a.with(b).0, bits | other);
    assert_eq!(a.meets(b), bits & other != 0);
    assert_eq!(a.when(true), a);
    assert!(!a.when(false).meets(b));
}

/// 変化は、待つ要求があるときだけ合図して要求を一つ終え、無いときは一つに溜まって、次の要求をすぐ終える。
#[kani::proof]
#[kani::unwind(1)]
fn watch_requests() {
    let before = Requests { waiting: kani::any(), missed: kani::any() };
    kani::assume(before.waiting < u32::MAX);
    let (heard, signal) = before.hear();
    assert_eq!(signal, before.waiting > 0);
    assert_eq!(heard.waiting, if signal { before.waiting - 1 } else { 0 });
    assert_eq!(heard.missed, before.missed || !signal);
    let (asked, ready) = before.ask();
    assert_eq!(ready, before.missed);
    assert!(!asked.missed);
    assert_eq!(asked.waiting, before.waiting + u32::from(!ready));
    // 要求の無いあいだの変化は、次の要求をすぐ終える。
    let idle = Requests { waiting: 0, missed: false };
    assert!(idle.hear().0.ask().1);
}
