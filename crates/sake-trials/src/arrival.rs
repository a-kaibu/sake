//! Windows 実機で、台本の画面に着いたかの決め方。

use sake_raster::grid::{Grid, Part};

use crate::plan::{BLANK, SAME};

/// 前の操作の前と違う画面が出て、決めた間 動かなくなったかを、見えた画面から順に決める。
#[derive(Debug)]
pub struct Arrival {
    /// 前の操作の前の画面。
    before: Option<Grid>,
    still: u32,
    moved: bool,
    /// 動かないでいる画面と、それが見え始めた時刻 (ミリ秒)。
    held: Option<(u32, Grid)>,
}

impl Arrival {
    /// 画面 `before` から始める。動かない間 `still` はミリ秒。
    #[must_use]
    pub const fn new(before: Option<Grid>, still: u32) -> Self {
        Self { moved: before.is_none(), before, still, held: None }
    }

    /// 前の画面と違う画面が一度でも出たか。
    #[must_use]
    pub const fn moved(&self) -> bool {
        self.moved
    }

    /// 時刻 `now` (ミリ秒) に画面 `seen` (窓が無ければ `None`) が見えた。着いたら真。
    pub fn see(&mut self, now: u32, seen: Option<&Grid>) -> bool {
        let Some(grid) = seen else {
            self.held = None;
            return false;
        };
        self.moved = self.moved || !self.before.as_ref().is_some_and(|before| before.is(grid, &Part::whole(), SAME));
        if grid.is_blank(BLANK) {
            self.held = None;
            return false;
        }
        if !self.moved {
            return false;
        }
        match &self.held {
            Some((since, held)) if held.is(grid, &Part::whole(), SAME) => now.saturating_sub(*since) >= self.still,
            _ => {
                self.held = Some((now, grid.clone()));
                self.still == 0
            }
        }
    }
}

#[cfg(test)]
mod tests {
        use super::Arrival;
    use crate::plan::tests::half;

    #[test]
    fn an_arrival_is_a_new_screen_that_holds_still() {
        let (a, b, c, dark) = (Some(half(0, 90)), Some(half(90, 0)), Some(half(0, 200)), Some(half(5, 5)));
        for (before, seen, arrived) in [
            (&a, vec![(0, &a), (5, &a)], None),
            (&a, vec![(0, &a), (1, &b), (2, &b), (3, &b)], Some(3)),
            (&a, vec![(0, &b), (1, &c), (2, &c), (3, &c)], Some(3)),
            (&a, vec![(0, &dark), (9, &dark), (10, &a), (12, &a)], Some(12)),
            (&a, vec![(0, &b), (1, &None), (2, &b), (3, &b), (4, &b)], Some(4)),
            (&None, vec![(0, &a), (2, &a)], Some(2)),
        ] {
            let mut arrival = Arrival::new(before.clone(), 2);
            let got = seen.iter().find(|(now, grid)| arrival.see(*now, grid.as_ref())).map(|(now, _)| *now);
            assert_eq!(got, arrived);
        }
    }
}
