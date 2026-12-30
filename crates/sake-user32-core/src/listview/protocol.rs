//! 項目の状態を親に尋ねながら変える手順 (CHANGING の答えを受けて、次にすること)。規則は [`super`] の説明 (Windows 実機 guest/listview.golden)。

#[cfg(test)]
mod tests;

use super::{Change, FOCUSED, Plan};
use super::rows::Row;

/// 手順の次にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// 親に LVN_ITEMCHANGING を送って答えを問う。
    Changing(Change),
    /// 相手の CHANGING の答えを受ける。
    Asked {
        /// 組。
        plan: Plan,
        /// 拒まれた呼び出しを FALSE にするか。
        counts: bool,
    },
    /// フォーカスを手放す項目の CHANGING の答えを受ける。
    Released {
        /// 組。
        plan: Plan,
        /// 拒まれた呼び出しを FALSE にするか。
        counts: bool,
    },
    /// 状態を `apply` で変えて、違えば `told` の欄の CHANGED を送る。
    Commit {
        /// 当てる変え方。
        apply: Change,
        /// 知らせる欄。
        told: Change,
    },
    /// 呼び出しを FALSE で終える。
    Fail,
}

/// 組を始める。項目が無ければ何もしない。
///
/// # 契約
/// - 後: 相手の CHANGING を問うて [`Move::Asked`] @test(a_plan_for_a_missing_row_does_nothing)
#[must_use]
pub fn start(rows: &[Row], plan: Plan, counts: bool) -> Vec<Move> {
    if usize::try_from(plan.target.item).ok().and_then(|at| rows.get(at)).is_none() {
        return Vec::new();
    }
    vec![Move::Changing(plan.target), Move::Asked { plan, counts }]
}

/// 相手の CHANGING の答え `answer`。0 でない答えは拒み。
///
/// # 契約
/// - 後: 通れば、手放す項目があればその CHANGING を問い、無ければ変える。拒まれた `counts` の呼び出しは [`Move::Fail`] @test(a_refused_call_fails_only_when_it_counts) @test(a_release_is_asked_first)
#[must_use]
pub fn asked(plan: Plan, counts: bool, answer: u32) -> Vec<Move> {
    if answer != 0 {
        return if counts { vec![Move::Fail] } else { Vec::new() };
    }
    match plan.release {
        Some(release) => vec![Move::Changing(release), Move::Released { plan, counts }],
        None => vec![Move::Commit { apply: plan.target, told: plan.target }],
    }
}

/// フォーカスを手放す項目の CHANGING の答え `answer`。
///
/// # 契約
/// - 後: 通れば手放す項目、相手の順に変える。拒まれたら相手の他の欄だけを変える (知らせの欄は尋ねたまま) @test(a_refused_release_keeps_the_focus)
#[must_use]
pub fn released(plan: Plan, answer: u32) -> Vec<Move> {
    if answer != 0 {
        return vec![Move::Commit { apply: plan.target.without_focus(), told: plan.target }];
    }
    let release = plan.release.map(|release| Move::Commit { apply: release, told: release });
    release.into_iter().chain([Move::Commit { apply: plan.target, told: plan.target }]).collect()
}

/// 状態を `apply` で変える。変われば知らせる変える前の値 (`told` の欄) を返す。
///
/// # 契約
/// - 後: 項目が無いか変わらなければ `None`。フォーカスを立てた項目は、起点の無い一覧の起点になる @test(a_commit_reports_only_a_difference)
pub fn commit(rows: &mut [Row], mark: &mut Option<u32>, apply: Change, told: Change) -> Option<u32> {
    let row = rows.get_mut(usize::try_from(apply.item).ok()?)?;
    let now = apply.applied(row.state);
    if now == row.state {
        return None;
    }
    let was = told.current(row.state);
    row.state = now;
    if apply.applied(0) & FOCUSED != 0 {
        *mark = mark.or(Some(apply.item));
    }
    Some(was)
}
