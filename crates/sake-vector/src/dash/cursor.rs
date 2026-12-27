//! 破線の模様の中の現在の位置。

use crate::chord::{Cycle, Edge, advanced};
use crate::real::Double;
use super::NEAR;

/// 短過ぎる一回りの点と間を、線ごとに測りながら進む位置。
#[derive(Clone, Copy, Debug)]
pub(super) struct Cursor {
    /// 今の線の番号。
    pub(super) edge: usize,
    /// 今の線の始めの、一回りの中の位置と回った数。
    pub(super) turn: [Double; 2],
}

impl Cursor {
    /// 回った数 `turn` の、一回りの中の `prefix` の終わりの位置と、線の始めの点からの長さ。
    ///
    /// # 契約
    /// - 後: 角と同じ位置なら角。輪郭の終わりより先なら無限に遠い位置 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[Edge], (Double, Double), Cycle) -> (Double, Option<Double>))]
    pub(super) fn cut(&mut self, edges: &[Edge], (prefix, turn): (Double, Double), cycle: Cycle) -> (Double, Option<Double>) {
        while let Some(edge) = edges.get(self.edge) {
            if !edge.advances() {
                self.edge = self.edge.saturating_add(1);
                continue;
            }
            let [held, turns] = self.turn;
            let place = prefix - cycle.phase - held;
            let distance = (place + (turn - turns) * cycle.period) * edge.unit - edge.ahead;
            if edge.turns() && (distance - edge.length).abs().below(NEAR) {
                self.edge = self.edge.saturating_add(1);
                self.turn = [prefix - cycle.phase, turn];
                return (edge.to, None);
            }
            if distance.at_most(edge.length) {
                if edge.from.equals(Double::ZERO) && distance.below(Double::ZERO) {
                    return (distance / edge.stride, None);
                }
                let distance = distance.larger(Double::ZERO);
                let at = edge.from + distance / edge.stride;
                return (at, at.below(edge.to).then_some(distance));
            }
            if edge.turns() {
                let length = (edge.ahead + edge.length) * (Double::ONE / edge.unit);
                let [next, more] = advanced(held, length, cycle.period, cycle.period - cycle.phase);
                self.turn = [next, turns + more];
            }
            self.edge = self.edge.saturating_add(1);
        }
        (Double::ONE / Double::ZERO, None)
    }
}

/// 輪郭の線と、点と間の一回り。
#[derive(Clone, Copy, Debug)]
pub struct Ruler<'a> {
    /// 輪郭の線。
    pub edges: &'a [Edge],
    /// 一回り。
    pub cycle: Cycle,
    /// 始めの点へつながる輪郭か。
    pub closed: bool,
}
