//! ローダの錠 (`lock::entered`) の性質。

/// ローダの錠: 空いているか自分が持つときだけ入れ、深さは一つ増える。他のスレッドが持つときと、あふれるときは入らない。
#[kani::proof]
#[kani::unwind(1)]
fn loader_lock_depth() {
    let (depth, mine): (u32, bool) = (kani::any(), kani::any());
    match super::lock::entered(depth, mine) {
        Some(next) => assert!((depth == 0 || mine) && next - 1 == depth),
        None => assert!((depth != 0 && !mine) || depth == u32::MAX),
    }
}

