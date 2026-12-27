//! user32 の表の番号の進み方の証明。

/// 登録したメッセージとクラスの番号: 0xC000 から始まり、覚えた値から続けて取れば必ず大きくなる (同じ番号を二度返さない)。
#[kani::proof]
#[kani::unwind(1)]
fn user_next_atom() {
    use super::following;
    assert!(following(0) == Some((0xC000, 0xC001)));
    let next: u16 = kani::any();
    kani::assume(next >= 0xC000);
    match following(next) {
        Some((atom, after)) => {
            assert!(atom == next && after == next + 1);
            if let Some((second, _)) = following(after) {
                assert!(second > atom);
            }
        }
        None => assert!(next == 0xFFFF),
    }
}
