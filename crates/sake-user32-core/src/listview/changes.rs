//! 項目を足すときと消すときの、親に尋ねる組の並び。規則は [`super`] の説明。

use super::{Change, FOCUSED, Plan, SELECTED, Target, Wanted, set_state};

/// 状態を持たせて足した項目 `item` の、親に尋ねる組の並び。`states` は足した項目 (状態 0) を含む。
///
/// # 契約
/// - 拒む: [`set_state`] の拒むもの
/// - 後: 一つしか選べない一覧で選んで足すなら先に選んだ項目を外し、その後の状態の [`set_state`] @test(an_insert_deselects_first_on_a_single_selection) @test(sake::guests listview::the_default_host_matches_windows)
#[must_use]
pub fn inserted(states: &[u32], item: u32, wanted: Wanted, single: bool) -> Option<Vec<Plan>> {
    if !single || !wanted.selects() {
        return set_state(states, Target::One(item), wanted, single);
    }
    let mut after = states.to_vec();
    let mut plans = Vec::new();
    for (other, state) in (0u32..).zip(&mut after) {
        if other != item && *state & SELECTED != 0 {
            let target = Change { item: other, mask: SELECTED, bits: 0 };
            *state = target.applied(*state);
            plans.push(Plan { target, release: None });
        }
    }
    plans.extend(set_state(&after, Target::One(item), wanted, single)?);
    Some(plans)
}

/// 項目 `item` を消す前の、親に尋ねる組の並び。
///
/// # 契約
/// - 拒む: 範囲の外なら `None`
/// - 後: 選びを外し、フォーカスがあれば次の (終わりなら前の) 項目へ移す組 @test(a_delete_moves_the_focus_to_a_neighbour) @test(sake::guests listview::the_default_host_matches_windows)
#[must_use]
pub fn delete(states: &[u32], item: u32) -> Option<Vec<Plan>> {
    let &state = states.get(usize::try_from(item).ok()?)?;
    let mut plans = vec![Plan { target: Change { item, mask: SELECTED, bits: 0 }, release: None }];
    if state & FOCUSED != 0 {
        let release = Change { item, mask: FOCUSED, bits: 0 };
        let beyond = item.checked_add(1).filter(|&next| usize::try_from(next).is_ok_and(|next| next < states.len()));
        if let Some(neighbour) = beyond.or_else(|| item.checked_sub(1)) {
            plans.push(Plan { target: Change { item: neighbour, mask: FOCUSED, bits: FOCUSED }, release: Some(release) });
        }
    }
    Some(plans)
}
