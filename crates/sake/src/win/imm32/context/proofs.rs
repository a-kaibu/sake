//! ImmAssociateContext の付け替え (`association`) と既定の入力文脈の番号 (`next_default_context`) の性質。
//! Windows 実機との照合は guest/immctx.c の縦断試験。

use super::{FIRST_CONTEXT, association, next_default_context};

/// 前の入力文脈を返し、違う入力文脈を付けるときだけ付け替えが起き、既定の入力文脈の番号は NULL にならず順に増える。
#[kani::proof]
#[kani::unwind(1)]
fn imm_association_changes() {
    let current: u32 = kani::any();
    let requested: u32 = kani::any();
    let change = association(current, requested);
    assert_eq!(change.answer, current);
    assert_eq!(change.changes, current != requested);
    let made: u32 = kani::any();
    match next_default_context(made) {
        Some(context) => {
            assert!(context != 0);
            assert!(context >= FIRST_CONTEXT);
            assert_eq!(context - FIRST_CONTEXT, made);
        }
        None => assert!(made > u32::MAX - FIRST_CONTEXT),
    }
}
