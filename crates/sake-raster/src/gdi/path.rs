//! DC のパス: BeginPath から EndPath までの記録と、できたパス (guest/gdipath.golden と kikizake の GDI.PATH)。

use sake_geom::FillRule;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use std::ops::Range;

use super::figure::{Figure, Segment, Sixteenths, Spot, whole};
use super::region::Held;
use super::wide::{Nib, Uncut};
use super::{Rows, polygon, scan};
use crate::division::floor_div;
use crate::geom::Point;

/// 記録の間のパス。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Recording {
    /// 記録した輪郭。どれも線か曲線を持つ。
    figures: Vec<Figure>,
    /// 最後の輪郭を足した後で、位置を動かすか写像を変えたか。
    lifted: bool,
}

impl Recording {
    /// 今の位置 `from` から線を続ける。
    ///
    /// # 契約
    /// - 後: 最後の輪郭が開いていて `from` で終わり、その後で [`Bracket::lift`] していなければそこに足し、他は `from` から新しい輪郭を始める @test(lines_continue_the_figure_that_ends_here) @test(a_moved_position_starts_a_figure)
    pub fn extend(&mut self, from: Spot, segments: impl IntoIterator<Item = Segment>) {
        let segments = segments.into_iter();
        match self.figures.last_mut().filter(|last| !self.lifted && !last.closed && last.end() == from) {
            Some(open) => open.segments.extend(segments),
            None => self.figures.push(Figure { start: from, segments: segments.collect(), closed: false }),
        }
        self.lifted = false;
    }

    /// 輪郭 (あれば) を足す。
    ///
    /// # 契約
    /// - 後: 開いた輪郭の終わりに今の位置があれば、次の線はそこに続く @test(lines_continue_the_figure_that_ends_here)
    pub fn add(&mut self, figure: Option<Figure>) {
        if let Some(figure) = figure {
            self.figures.push(figure);
            self.lifted = false;
        }
    }

    /// 次の線に新しい輪郭を始めさせる。
    pub const fn lift(&mut self) {
        self.lifted = true;
    }

    /// 最後の輪郭を閉じる (CloseFigure)。輪郭が無ければ何もしない。
    ///
    /// # 契約
    /// - 後: 最後の輪郭は閉じている @test(lines_continue_the_figure_that_ends_here)
    pub fn close(&mut self) {
        if let Some(last) = self.figures.last_mut() {
            last.closed = true;
        }
    }

    /// 記録を終えたパス (EndPath)。
    fn finished(self) -> Path {
        Path { figures: self.figures }
    }
}

/// 28.4 の装置の点に最も近い画素の点 (真ん中は大きい方)。
///
/// # 契約
/// - 後: 28.4 の点を画素の 1/2 で切り上げたもの @test(points_round_to_the_nearest_pixel)
#[must_use]
pub fn nearest(Sixteenths(Point { x, y }): Sixteenths) -> Point<i64> {
    let near = |v: i32| floor_div(i64::from(v).saturating_add(8), 16);
    Point { x: near(x), y: near(y) }
}

/// 記録を終えたパス。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Path {
    /// 輪郭の並び。
    figures: Vec<Figure>,
}

impl Path {
    /// 輪郭の並び。
    #[must_use]
    pub fn figures(&self) -> &[Figure] {
        &self.figures
    }

    /// 全ての輪郭を装置の画素で `by` だけずらしたパス ([`Figure::displaced`])。
    ///
    /// # 契約
    /// - 後: 輪郭の数は同じで、各輪郭は [`Figure::displaced`] @test(a_displaced_figure_moves_every_point)
    #[must_use]
    pub fn displaced(&self, by: Point<i32>) -> Path {
        let mut figures = Vec::with_capacity(self.figures.len());
        for figure in &self.figures {
            figures.push(figure.displaced(by));
        }
        Path { figures }
    }

    /// GetPath の 28.4 の装置の点と型の番号。
    #[must_use]
    pub fn points(&self) -> Vec<(Sixteenths, u8)> {
        self.figures.iter().flat_map(Figure::points).collect()
    }

    /// 塗る図形: 輪郭の曲線を折れ線にして、どれも閉じたもの。輪郭が無ければ `None`。
    ///
    /// # 契約
    /// - 後: 全ての点が画素の点なら [`Loops::Pixels`] @test(curves_fill_between_pixels)
    #[must_use]
    pub fn loops(&self) -> Option<Loops> {
        let fixed: Vec<Vec<Spot>> = self.figures.iter().map(Figure::corners).collect();
        if fixed.is_empty() {
            return None;
        }
        let pixel = |&at: &Spot| Some(Point { x: floor_div(at.0, 16), y: floor_div(at.1, 16) }).filter(|&pixel| whole(pixel) == at).map(|Point { x, y }| (x, y));
        let pixels: Option<Vec<Vec<(i64, i64)>>> = fixed.iter().map(|corners| corners.iter().map(pixel).collect()).collect();
        Some(pixels.map(Loops::Pixels).absent(Absent::Omitted, Loops::Fixed(fixed)))
    }

    /// 曲線を折れ線にする (FlattenPath)。
    pub fn flatten(&mut self) {
        for figure in &mut self.figures {
            *figure = figure.flattened();
        }
    }

    /// 輪郭を `nib` でなぞった跡の輪郭にする (WidenPath)。どの輪も閉じた輪郭になる。
    ///
    /// # 契約
    /// - 後: [`Nib::trace`] の輪の並び @test(widening_closes_every_loop)
    pub fn widen(&mut self, nib: &Nib) -> Result<(), Uncut> {
        let loops: Vec<Vec<Vec<Spot>>> = self.figures.iter().map(|figure| nib.trace(figure)).collect::<Result<_, _>>()?;
        self.figures = loops.into_iter().flatten().filter_map(|spots| Figure::polyline(&spots, true)).collect();
        Ok(())
    }
}

/// パスの塗る図形。画素の点だけの図形と曲線のある図形とで、GDI の走査の仕方が違う (kikizake の GDI.PATH.FILL と GDI.PATH.FILLFIX)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Loops {
    /// 画素の点の多角形。
    Pixels(Vec<Vec<(i64, i64)>>),
    /// 28.4 の点の多角形。
    Fixed(Vec<Vec<Spot>>),
}

impl Loops {
    /// 塗る画素の、`rows` の中の行ごとの区間。
    #[must_use]
    pub fn rows(&self, rule: FillRule, rows: Range<i64>) -> Rows {
        match self {
            Loops::Pixels(loops) => polygon::rows(loops, rule, rows),
            Loops::Fixed(loops) => scan::polygon_rows(loops, rule, rows),
        }
    }

    /// 塗る画素の領域 (PathToRegion と SelectClipPath)。
    #[must_use]
    pub fn region(&self, rule: FillRule) -> Held {
        match self {
            Loops::Pixels(loops) => polygon::loops_region(loops, rule),
            Loops::Fixed(loops) => polygon::fixed_region(loops, rule),
        }
    }
}

/// DC のパスの状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub enum Bracket {
    /// パスは無い。
    #[default]
    None,
    /// 記録の途中。
    Open(Recording),
    /// 記録を終えた。
    Closed(Path),
}

impl Bracket {
    /// 記録を始める (BeginPath)。前のパスと記録は捨てる。
    pub fn begin(&mut self) {
        *self = Bracket::Open(Recording::default());
    }

    /// 記録を終える (EndPath)。記録の途中でなければ偽で、何も変えない。
    ///
    /// # 契約
    /// - 後: 真なら [`Bracket::Closed`] @test(only_an_open_bracket_ends)
    pub fn end(&mut self) -> bool {
        let Bracket::Open(recording) = self else { return false };
        *self = Bracket::Closed(std::mem::take(recording).finished());
        true
    }

    /// 記録の途中なら、次の線に新しい輪郭を始めさせる (MoveToEx と写像の変更)。
    ///
    /// # 契約
    /// - 後: 輪郭は増えない @test(a_moved_position_starts_a_figure)
    pub const fn lift(&mut self) {
        if let Bracket::Open(recording) = self {
            recording.lift();
        }
    }

    /// 記録の途中か。
    #[must_use]
    pub const fn records(&self) -> bool {
        matches!(self, Bracket::Open(_))
    }

    /// 記録の途中なら、その記録。
    #[must_use]
    pub const fn recording(&mut self) -> Option<&mut Recording> {
        match self {
            Bracket::Open(recording) => Some(recording),
            Bracket::None | Bracket::Closed(_) => None,
        }
    }

    /// 記録を終えたパス。
    #[must_use]
    pub const fn finished(&self) -> Option<&Path> {
        match self {
            Bracket::Closed(path) => Some(path),
            Bracket::None | Bracket::Open(_) => None,
        }
    }

    /// 記録を終えたパスを取り出し、パスの無い状態にする。記録を終えたパスが無ければ `None` で、何も変えない。
    ///
    /// # 契約
    /// - 後: 取り出せば [`Bracket::None`] @test(only_an_open_bracket_ends)
    pub fn take(&mut self) -> Option<Path> {
        let Bracket::Closed(path) = self else { return None };
        let path = std::mem::take(path);
        *self = Bracket::None;
        Some(path)
    }

    /// 記録を終えたパスを変えるために借りる。
    #[must_use]
    pub const fn finished_mut(&mut self) -> Option<&mut Path> {
        match self {
            Bracket::Closed(path) => Some(path),
            Bracket::None | Bracket::Open(_) => None,
        }
    }
}

#[cfg(test)]
mod tests;
