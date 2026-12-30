//! 用意した頭の決まりの証明。

use super::Buffers;

/// 用意した頭は、番地が同じで、元も先も増えず、先を後から空にしていないときだけ変換できる。
#[kani::proof]
#[kani::unwind(1)]
fn acm_prepared_buffers() {
    let before = Buffers { source: kani::any(), given: kani::any(), target: kani::any(), room: kani::any() };
    let now = Buffers { source: kani::any(), given: kani::any(), target: kani::any(), room: kani::any() };
    let same = before.source == now.source && before.target == now.target;
    let fits = now.given <= before.given && now.room <= before.room && !(now.room == 0 && before.room > 0);
    assert_eq!(before.hold(&now), same && fits);
}
