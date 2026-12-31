//! 測るまでの手順と、行の中のオブジェクト。

use sake_save::Save;

use crate::compose::conflicts;
use crate::layout::state::Layout;

/// オブジェクトの呼び出し一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Call {
    /// AddRef。
    AddRef(u32),
    /// 行の中のオブジェクトの GetMetrics。
    Metrics(u32),
    /// GetBreakConditions。
    Breaks(u32),
    /// 行の中のオブジェクトの GetOverhangMetrics。
    Overhang(u32),
    /// 切り詰めの印の GetOverhangMetrics。
    SignOverhang(u32),
    /// 切り詰めの印の GetMetrics。
    SignMetrics(u32),
    /// Release。
    Release(u32),
}

/// 文字列の中の、隣り合うオブジェクトの範囲の続きごとの、行の中のオブジェクトとその描画の効果 (範囲の順)。
fn inline_runs(layout: &Layout) -> Vec<Vec<(u32, u32)>> {
    let mut runs: Vec<Vec<(u32, u32)>> = vec![Vec::new()];
    for span in layout.styles.all().iter().filter(|span| usize::try_from(span.first).is_ok_and(|first| first < layout.text.len())) {
        match span.value.inline {
            0 => runs.push(Vec::new()),
            object => {
                if let Some(run) = runs.last_mut() {
                    run.push((object, span.value.effect));
                }
            }
        }
    }
    runs.retain(|run| !run.is_empty());
    runs
}

/// 範囲ごとの行の中のオブジェクト。
pub(super) fn inline_objects(layout: &Layout) -> Vec<u32> {
    inline_runs(layout).iter().flatten().map(|(object, _)| *object).collect()
}

/// 測った値と共に持つ参照: 範囲ごとのオブジェクトと、その範囲の描画の効果。
pub(super) fn held_of(layout: &Layout) -> Vec<u32> {
    inline_runs(layout).iter().flatten().flat_map(|(object, effect)| [*object, *effect]).filter(|object| *object != 0).collect()
}

/// 寸法か描画の前に、測る呼び出しか、前の参照を放す呼び出しがあるか。
pub(super) fn unmeasured(layout: &Layout) -> bool {
    layout.measured.is_none() && !conflicts(layout) && (!inline_objects(layout).is_empty() || signed(layout) || !layout.held.is_empty())
}

/// 切り詰めの印を使うか。
pub(super) const fn signed(layout: &Layout) -> bool {
    layout.format.sign != 0 && layout.format.trimming.granularity != 0
}

/// 測る呼び出し。並びは終わりから呼ぶ順。
pub(super) fn steps(layout: &Layout) -> Vec<Call> {
    let objects = inline_objects(layout);
    let mut steps: Vec<Call> = held_of(layout).into_iter().map(Call::AddRef).collect();
    for run in inline_runs(layout) {
        steps.extend(run.iter().map(|(object, _)| Call::Metrics(*object)));
        steps.extend(run.iter().map(|(object, _)| Call::Breaks(*object)));
    }
    let mut again = objects.clone();
    again.dedup();
    steps.extend(again.into_iter().map(Call::Metrics));
    if signed(layout) {
        steps.push(Call::SignMetrics(layout.format.sign));
    }
    steps.reverse();
    steps
}

/// はみ出しを読む呼び出し。並びは終わりから呼ぶ順。`signs` が空なら、範囲ごとの行の中のオブジェクトの GetMetrics と GetOverhangMetrics。
/// 他は `signs` (切り詰めた行ごとの印) の全ての GetMetrics の後で全ての GetOverhangMetrics。
pub(super) fn overhang_steps(layout: &Layout, signs: &[u32]) -> Vec<Call> {
    let mut steps: Vec<Call> = inline_objects(layout).into_iter().flat_map(|object| [Call::Metrics(object), Call::Overhang(object)]).collect();
    steps.extend(signs.iter().map(|sign| Call::SignMetrics(*sign)));
    steps.extend(signs.iter().map(|sign| Call::SignOverhang(*sign)));
    steps.reverse();
    steps
}
