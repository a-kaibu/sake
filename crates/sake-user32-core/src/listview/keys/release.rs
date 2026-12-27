//! フォーカスを手放した後の手順 ([`super`])。

use super::{Follow, Phase};
use crate::listview::{Change, FOCUSED, Plan, SELECTED, Target, Wanted, set_state};

/// フォーカスを手放した後の手順。
///
/// # 契約
/// - 後: 先に選びを外すなら外す手順と選ぶ手順、他は `then` だけ @test(a_key_keeps_one_focus_and_single_selection) @test(sake::guests listkeys::the_default_host_matches_windows)
#[must_use]
pub fn released(then: Follow) -> Vec<Phase> {
    match then {
        Follow::Select { item, refocus, clear: true } => vec![Phase::Clear, Phase::Follow(Follow::Select { item, refocus, clear: false })],
        Follow::Select { clear: false, .. } | Follow::Focus(_) | Follow::Marked { .. } => vec![Phase::Follow(then)],
    }
}

/// フォーカスを手放した後の手順 `follow` が、親に尋ねる組の並び。
///
/// # 契約
/// - 拒む: 範囲の外の項目なら `None`
/// - 後: フォーカスを立てるか、[`set_state`] の選んでフォーカスを立てる組 (`clear` は [`released`] が手順に分ける) @test(a_plain_move_selects_only_the_destination) @test(sake::guests listkeys::the_default_host_matches_windows)
#[must_use]
pub fn follow(states: &[u32], follow: Follow, single: bool) -> Option<Vec<Plan>> {
    let focus = |item| Plan { target: Change { item, mask: FOCUSED, bits: FOCUSED }, release: None };
    let both = Wanted { mask: FOCUSED | SELECTED, bits: FOCUSED | SELECTED };
    match follow {
        Follow::Focus(item) => Some(vec![focus(item)]),
        Follow::Marked { item, bits } => Some(vec![Plan { target: Change { item, mask: SELECTED, bits }, release: None }, focus(item)]),
        Follow::Select { item, refocus, clear: _ } => {
            let mut plans = set_state(states, Target::One(item), both, single)?;
            if refocus {
                plans.push(focus(item));
            }
            Some(plans)
        }
    }
}
