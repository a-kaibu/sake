//! `LineDDA`: 線の画素の座標を順に呼び戻しへ渡す。
//!
//! 主な方向に 1 ずつ進み、従う方向は始点からの長さがちょうど半分のとき始点の側に丸める。終点は渡さない。どの向きも同じ。

use sake_num::Clamped as _;
use sake_raster::geom::Point;
use sake_save::Save;
use sake_winapi::args::{Coord, Param};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Callout, Passed};
/// BOOL の偽。
const FALSE: u32 = 0;
/// BOOL の真。
const TRUE: u32 = 1;

/// 始点と終点の画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Dda {
    /// 始点。
    pub from: (i32, i32),
    /// 終点 (渡さない)。
    pub to: (i32, i32),
}

/// 線の画素の数。
#[must_use]
pub fn count(line: Dda) -> u32 {
    line.to.0.abs_diff(line.from.0).max(line.to.1.abs_diff(line.from.1))
}

/// 始点から `index` 番目の画素。`index` が [`count`] 以上なら無い。
#[must_use]
pub fn point(line: Dda, index: u32) -> Option<Point<i32>> {
    let long = count(line);
    if index >= long {
        return None;
    }
    Some(Point { x: along(line.from.0, line.to.0, index, long), y: along(line.from.1, line.to.1, index, long) })
}

/// 一つの方向の `index` 番目の座標: `from` から `to` へ `index / long` だけ進み、半分は `from` の側へ。
fn along(from: i32, to: i32, index: u32, long: u32) -> i32 {
    let short = u128::from(to.abs_diff(from));
    let twice = u128::from(long).saturating_mul(2);
    let near = u128::from(index).saturating_mul(short).saturating_mul(2).saturating_add(u128::from(long.saturating_sub(1)));
    let moved = i64::clamped(near.checked_div(twice).unwrap_or_default());
    i32::clamped(if to < from { i64::from(from).saturating_sub(moved) } else { i64::from(from).saturating_add(moved) })
}

/// 途中の `LineDDA`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Walk {
    target: u32,
    data: u32,
    line: Dda,
    index: u32,
}

/// 次の画素の呼び戻し、無ければ TRUE で終わる。
fn advance(mut walk: Walk) -> Step<Callout, Walk> {
    let Some(at) = point(walk.line, walk.index) else { return Step::Done(Answer::new(TRUE)) };
    walk.index = walk.index.saturating_add(1);
    Step::Ask(Callout { target: walk.target, passed: Passed::Point { x: at.x, y: at.y }, data: u64::from(walk.data) }, walk)
}

/// `LineDDA(x1, y1, x2, y2, 呼び戻し, lParam)`。呼び戻しが NULL なら FALSE、他は全部の画素を渡して TRUE。最後のエラーは
/// 変えない。
pub struct LineDda;

impl Operation for LineDda {
    type Args = (Coord, Coord, Coord, Coord, Va, Param);
    type State<'a> = ();
    type Ask = Callout;
    type Next = Walk;

    fn start((): (), (x1, y1, x2, y2, target, data): Self::Args) -> Result<Step<Callout, Walk>, Halt> {
        if target.get() == 0 {
            return Ok(Step::Done(Answer::new(FALSE)));
        }
        let line = Dda { from: (x1.0, y1.0), to: (x2.0, y2.0) };
        Ok(advance(Walk { target: target.get(), data: data.0, line, index: 0 }))
    }

    fn resume((): (), walk: Walk, _result: u32) -> Result<Step<Callout, Walk>, Halt> {
        Ok(advance(walk))
    }
}

#[cfg(test)]
mod tests;
