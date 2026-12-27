//! キーとマウスの手順の性質の試験が使う、手順の実行と一覧の生成。

use proptest::prelude::*;

use super::{Phase, follow, released};
use crate::listview::{Change, FOCUSED, Plan, SELECTED, Target, Wanted, set_state};

fn apply(states: &mut [u32], plans: Vec<Plan>) {
    for plan in plans {
        for change in plan.release.into_iter().chain([plan.target]) {
            let at = usize::try_from(change.item).unwrap();
            states[at] = change.applied(states[at]);
        }
    }
}

/// 親が何も拒まないときの、手順を行った後の状態。
pub(in crate::listview) fn run(states: &[u32], single: bool, phases: &[Phase]) -> Vec<u32> {
    let mut after = states.to_vec();
    for &phase in phases {
        match phase {
            Phase::Change(target) => apply(&mut after, vec![Plan { target, release: None }]),
            Phase::Clear => {
                let plans = set_state(&after, Target::All, Wanted { mask: SELECTED, bits: 0 }, single).unwrap();
                apply(&mut after, plans);
            }
            Phase::Release { item, then } => {
                apply(&mut after, vec![Plan { target: Change { item, mask: FOCUSED, bits: 0 }, release: None }]);
                after = run(&after, single, &released(then));
            }
            Phase::Follow(then) => {
                let plans = follow(&after, then, single).unwrap();
                apply(&mut after, plans);
            }
        }
    }
    after
}

pub(in crate::listview) fn marked(states: &[u32], bit: u32) -> Vec<usize> {
    states.iter().enumerate().filter(|&(_, &state)| state & bit != 0).map(|(at, _)| at).collect()
}

/// フォーカスが一つ以下の一覧 (一つしか選べないなら選びも一つ以下) と、一つしか選べないか。
pub(in crate::listview) fn states() -> impl Strategy<Value = (Vec<u32>, bool)> {
    (proptest::collection::vec(any::<bool>(), 1..8), any::<Option<prop::sample::Index>>(), any::<bool>()).prop_map(|(selected, focus, single)| {
        let focus = focus.map(|at| at.index(selected.len()));
        let mut left = true;
        let states = selected
            .iter()
            .enumerate()
            .map(|(at, &chosen)| {
                let chosen = chosen && (!single || core::mem::take(&mut left));
                let held = if focus == Some(at) { FOCUSED } else { 0 };
                held | if chosen { SELECTED } else { 0 }
            })
            .collect();
        (states, single)
    })
}
