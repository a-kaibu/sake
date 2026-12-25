//! 利用者の名前の入れ物の証明。

/// 名前が収まるのは、終わりの 0 を含む 5 バイト以上の入れ物だけ。任意の大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn account_name_room() {
    let room: u32 = kani::any();
    assert_eq!(super::fits(room), room > 4);
}
