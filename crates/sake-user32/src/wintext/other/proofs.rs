//! 別のスレッドの題名の、大きさと返す長さの証明。

/// 正の大きさだけを受け、返す長さは手続きの答えと大きさ + 2 の小さい方。任意の大きさと答え。
#[kani::proof]
#[kani::unwind(1)]
fn user_other_text_length() {
    let (size, answer): (u32, u32) = kani::any();
    match super::Size::new(size) {
        None => assert!(size == 0 || size > i32::MAX.cast_unsigned()),
        Some(room) => {
            let most = u64::from(size) + 2;
            assert!(size != 0 && size <= i32::MAX.cast_unsigned());
            assert_eq!(u64::from(room.returned(answer)), u64::from(answer).min(most));
        }
    }
}
