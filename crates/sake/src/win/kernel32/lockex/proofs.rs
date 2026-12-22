//! 錠の旗の Kani ハーネス。対象関数と入力範囲は docs/proofs.tsv。

use super::asked;
use crate::svc::files::Hold;

/// 下の二つのビットだけが掛け方と待ち方を決める。
#[kani::proof]
#[kani::unwind(1)]
fn lock_flags_choose_the_hold() {
    let flags: u32 = kani::any();
    let (hold, at_once) = asked(flags);
    assert_eq!(flags & 3, u32::from(at_once) + if hold == Hold::Exclusive { 2 } else { 0 });
}
