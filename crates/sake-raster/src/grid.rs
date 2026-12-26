//! 画面を 32x24 の升に分けた平均の色。違う機械で動かした同じ場面を、絵を持たずに見比べるために使う。

use sake_num::{Absent, OrAbsent as _};

use crate::geom::{Rect, Size};

/// 横と縦の升の数。
const CELLS_X: u32 = 32;
const CELLS_Y: u32 = 24;
/// 升の色 (青・緑・赤) の数。
const COLORS: usize = 2304;

/// 升ごとの平均の色 (青・緑・赤、端数は切り捨て、上の行の左から)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid(Vec<u8>);

/// 同じ画面とみなす境 (この値を超えなければ同じ)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Same {
    /// 違う升とみなさない、色の差。
    pub gap: u8,
    /// 違う升の数。
    pub cells: u32,
    /// 全ての色の差の和。
    pub total: u32,
}

/// 二つの画面の違い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Difference {
    /// 色のどれかが [`Same::gap`] より違う升の数。
    pub cells: u32,
    /// 全ての色の差の和。
    pub total: u32,
}

/// 比べる升。ウィンドウの画面からはみ出した所は人に見えず、記録とも比べられない: Windows では PrintWindow がウィンドウに描き直させるので
/// 記録には写るが、ウィンドウの DC に描いた画素は画面の外に残らない (Windows 実機 guest/overscr.golden)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part(Vec<bool>);

/// 長さ `size` を `count` に分けた升ごとに、全体が `from` 以上 `to` 未満にあるか。
fn within(count: u32, size: u32, (from, to): (i64, i64)) -> Vec<bool> {
    let edge = |at: u32| i64::from(at).saturating_mul(i64::from(size)).checked_div(i64::from(count)).absent_default(Absent::DividedByZero);
    (0..count).map(|at| from <= edge(at) && edge(at.saturating_add(1)) <= to).collect()
}

impl Part {
    /// 全ての升。
    #[must_use]
    pub fn whole() -> Self {
        Self(vec![true; COLORS / 3])
    }

    /// 画面の升のうち、全ての画素が `visible` (画面の左上から数える) の中にあるもの。
    #[must_use]
    pub fn inside(Size { width, height }: Size<u32>, visible: Rect<i64>) -> Self {
        let (columns, rows) = (within(CELLS_X, width, (visible.left, visible.right)), within(CELLS_Y, height, (visible.top, visible.bottom)));
        Self(rows.iter().flat_map(|row| columns.iter().map(move |column| *row && *column)).collect())
    }

    /// 升の数。
    fn count(&self) -> u64 {
        self.0.iter().map(|shown| u64::from(*shown)).sum()
    }
}

impl Grid {
    /// 画素 (一つ 4 バイトの青・緑・赤・残り、上の行から) を升に分ける。升より小さいか、画素の数が大きさと合わなければ `None`。
    #[must_use]
    pub fn of(Size { width, height }: Size<u32>, pixels: &[u8]) -> Option<Self> {
        let stride = usize::try_from(width.checked_mul(4)?).ok()?;
        if width < CELLS_X || height < CELLS_Y || pixels.len() != stride.checked_mul(usize::try_from(height).ok()?)? {
            return None;
        }
        let edge = |at: u32, count: u32, size: u32| usize::try_from(u64::from(at).checked_mul(u64::from(size))?.checked_div(u64::from(count))?).ok();
        let rows: Vec<&[u8]> = pixels.chunks_exact(stride).collect();
        let mut colors = Vec::with_capacity(COLORS);
        for cy in 0..CELLS_Y {
            let band = rows.get(edge(cy, CELLS_Y, height)?..edge(cy.saturating_add(1), CELLS_Y, height)?)?;
            for cx in 0..CELLS_X {
                let (from, to) = (edge(cx, CELLS_X, width)?.checked_mul(4)?, edge(cx.saturating_add(1), CELLS_X, width)?.checked_mul(4)?);
                let (mut sums, mut count) = ([0_u64; 3], 0_u64);
                for row in band {
                    for pixel in row.get(from..to)?.as_chunks::<4>().0 {
                        count = count.saturating_add(1);
                        for (sum, value) in sums.iter_mut().zip(pixel) {
                            *sum = sum.saturating_add(u64::from(*value));
                        }
                    }
                }
                for sum in sums {
                    colors.push(u8::try_from(sum.checked_div(count)?).ok()?);
                }
            }
        }
        Some(Self(colors))
    }

    /// 16 進の色の並び ([`Grid::hex`] の逆) を読む。
    ///
    /// # Errors
    ///
    /// 16 進でないか、色の数が違う。
    pub fn read(hex: &str) -> Result<Self, String> {
        let colors = hex.as_bytes().chunks(2).map(|pair| std::str::from_utf8(pair).ok().and_then(|pair| u8::from_str_radix(pair, 16).ok()));
        let colors: Vec<u8> = colors.collect::<Option<_>>().ok_or("升の色が 16 進でない")?;
        if colors.len() == COLORS { Ok(Self(colors)) } else { Err(format!("升の色の数が違う: {}", colors.len())) }
    }

    /// 16 進の色の並び。
    #[must_use]
    pub fn hex(&self) -> String {
        let digit = |value: u8| char::from_digit(u32::from(value), 16);
        self.0.iter().flat_map(|value| [digit(value >> 4), digit(value & 15)]).flatten().collect()
    }

    /// 升 `part` での `other` との違い。
    #[must_use]
    pub fn difference(&self, other: &Self, part: &Part, gap: u8) -> Difference {
        let mut found = Difference { cells: 0, total: 0 };
        for ((a, b), _) in self.0.chunks(3).zip(other.0.chunks(3)).zip(&part.0).filter(|(_, shown)| **shown) {
            let gaps = || a.iter().zip(b).map(|(a, b)| a.abs_diff(*b));
            if gaps().any(|found| found > gap) {
                found.cells = found.cells.saturating_add(1);
            }
            for gap in gaps() {
                found.total = found.total.saturating_add(u32::from(gap));
            }
        }
        found
    }

    /// 升 `part` が `other` と、境 `same` の中で同じか。境は全ての升に対する数なので、比べる升の割合だけに縮める。比べる升が無ければ同じとはみなさない。
    #[must_use]
    pub fn is(&self, other: &Self, part: &Part, same: Same) -> bool {
        let (found, count) = (self.difference(other, part, same.gap), part.count());
        let whole = Part::whole().count();
        let allowed = |found: u32, limit: u32| u64::from(found).saturating_mul(whole) <= u64::from(limit).saturating_mul(count);
        count > 0 && allowed(found.cells, same.cells) && allowed(found.total, same.total)
    }

    /// 一色の画面 (場面と場面の間の暗転) か。どの升も、最初の升との差が `slack` 以下。
    #[must_use]
    pub fn is_blank(&self, slack: u8) -> bool {
        let first = self.0.get(..3).absent_default(Absent::PastEnd);
        self.0.chunks(3).all(|cell| cell.iter().zip(first).all(|(value, first)| value.abs_diff(*first) <= slack))
    }
}

#[cfg(test)]
mod tests {
    use super::{Difference, Grid, Part, Same};
    use crate::geom::{Rect, Size};

    fn plain(value: u8) -> Vec<u8> {
        vec![value; 64 * 48 * 4]
    }

    /// 下位の 8 ビット。
    fn low(value: u32) -> u8 {
        let [low, ..] = value.to_le_bytes();
        low
    }

    #[test]
    fn cells_are_floored_means() {
        let pixels: Vec<u8> = (0..50_u32).flat_map(|y| (0..70_u32).flat_map(move |x| [x * 3 + y, x * y, y * 5 + 7, 0].map(low))).collect();
        let grid = Grid::of(Size { width: 70, height: 50 }, &pixels).unwrap();
        // 升 (1, 1) は x 2..4・y 2..4。
        let mean = |color: fn(u32, u32) -> u32| low((2..4).flat_map(|y| (2..4).map(move |x| color(x, y))).sum::<u32>() / 4);
        assert_eq!(grid.0[33 * 3..34 * 3], [mean(|x, y| x * 3 + y), mean(|x, y| x * y), mean(|_, y| y * 5 + 7)]);
        assert_eq!(Grid::of(Size { width: 20, height: 50 }, &[0; 20 * 50 * 4]), None);
        assert_eq!(Grid::of(Size { width: 70, height: 50 }, &pixels[1..]), None);
    }

    #[test]
    fn a_grid_is_read_back_from_its_text() {
        let grid = Grid::of(Size { width: 64, height: 48 }, &plain(0xA7)).unwrap();
        assert_eq!(Grid::read(&grid.hex()), Ok(grid));
        assert!(Grid::read("0909").unwrap_err().contains("数が違う: 2"));
        assert!(Grid::read("zz").unwrap_err().contains("16 進でない"));
    }

    #[test]
    fn the_limits_decide_sameness() {
        let (base, mut other) = (plain(10), plain(10));
        for byte in &mut other[..4] {
            *byte = 90;
        }
        let (base, other) = (Grid::of(Size { width: 64, height: 48 }, &base).unwrap(), Grid::of(Size { width: 64, height: 48 }, &other).unwrap());
        // 升は 2x2 画素なので、一つの画素の差 80 は升の差 20。
        assert_eq!(base.difference(&other, &Part::whole(), 19), Difference { cells: 1, total: 60 });
        assert_eq!(base.difference(&other, &Part::whole(), 20), Difference { cells: 0, total: 60 });
        for (same, wanted) in [((19, 1, 60), true), ((19, 0, 60), false), ((20, 0, 60), true), ((20, 0, 59), false)] {
            assert_eq!(base.is(&other, &Part::whole(), Same { gap: same.0, cells: same.1, total: same.2 }), wanted, "{same:?}");
        }
        assert!(base.is_blank(0) && other.is_blank(20) && !other.is_blank(19));
    }

    #[test]
    fn only_the_visible_cells_are_compared() {
        // 64x48 の画面の右の 3 画素が見えない: 升は 2 画素なので、右の 2 列 (31 列目と、一部だけ見える 30 列目) を比べない。
        let part = Part::inside(Size { width: 64, height: 48 }, Rect { left: -5, top: 0, right: 61, bottom: 48 });
        assert_eq!(part.count(), 30 * 24);
        let recorded = Grid::of(Size { width: 64, height: 48 }, &plain(10)).unwrap();
        let drawn = |from: usize| {
            let row: Vec<u8> = (0..64).flat_map(|x| [if x < from { 10 } else { 90 }; 4]).collect();
            Grid::of(Size { width: 64, height: 48 }, &row.repeat(48)).unwrap()
        };
        let same = Same { gap: 0, cells: 0, total: 0 };
        for (from, all, visible) in [(64, true, true), (60, false, true), (58, false, false)] {
            assert_eq!((drawn(from).is(&recorded, &Part::whole(), same), drawn(from).is(&recorded, &part, same)), (all, visible), "{from}");
        }
        // 境も比べる升の割合に縮む: 半分の升なら半分の数まで。
        let half = Part::inside(Size { width: 64, height: 48 }, Rect { left: 32, top: 0, right: 64, bottom: 48 });
        for (cells, wanted) in [(48, true), (47, false)] {
            assert_eq!(drawn(62).is(&recorded, &half, Same { gap: 0, cells, total: 100_000 }), wanted, "{cells}");
        }
        // 何も見えていなければ、何とも同じでない。
        let hidden = Part::inside(Size { width: 64, height: 48 }, Rect { left: 64, top: 0, right: 90, bottom: 48 });
        assert!(!recorded.is(&recorded, &hidden, same));
    }
}
