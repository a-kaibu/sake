//! 更新の領域の新しさの、任意の組についての性質。

use super::became;

/// 任意の変わり方: 新しいのは、空でなく、かつ空から変わったか前から新しいときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_update_becomes_new() {
    let (was_empty, empty, fresh): (bool, bool, bool) = kani::any();
    let new = became(was_empty, empty, fresh);
    assert!(!(new && empty));
    assert!(empty || new == (was_empty || fresh));
}
