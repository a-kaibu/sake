//! DC のパス: BeginPath から EndPath までの記録と、できたパス (guest/gdipath.golden と kikizake の GDI.PATH)。

use super::figure::{Figure, Segment, Spot};
use crate::division::floor_div;

/// 記録の間のパス。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recording {
    /// 記録した輪郭。閉じていない最後の輪郭には線が続く。
    figures: Vec<Figure>,
}

impl Recording {
    /// 新しい輪郭を `at` から始める (MoveToEx)。前の輪郭が点だけなら置き換える。
    ///
    /// # 契約
    /// - 後: 最後の輪郭は `at` の点だけ @test(a_lone_point_is_replaced)
    pub fn move_to(&mut self, at: Spot) {
        self.drop_lone_point();
        self.figures.push(Figure::point(at));
    }

    /// 開いた輪郭に続ける。無ければ今の位置 `position` から始める。
    ///
    /// # 契約
    /// - 後: 最後の輪郭が `segments` で終わる @test(lines_continue_the_open_figure)
    pub fn extend(&mut self, position: Spot, segments: impl IntoIterator<Item = Segment>) {
        if self.figures.last().is_none_or(|last| last.closed) {
            self.figures.push(Figure::point(position));
        }
        if let Some(open) = self.figures.last_mut() {
            open.segments.extend(segments);
        }
    }

    /// 輪郭を足す。前の輪郭は、点だけでも残る。
    pub fn add(&mut self, figure: Figure) {
        self.figures.push(figure);
    }

    /// 輪郭を足す。前の輪郭が点だけなら置き換える。
    pub fn replace(&mut self, figure: Figure) {
        self.drop_lone_point();
        self.figures.push(figure);
    }

    /// 開いた輪郭を閉じる (CloseFigure)。線の無い輪郭と閉じた輪郭は変えない。
    ///
    /// # 契約
    /// - 後: 線のある最後の輪郭は閉じている @test(lines_continue_the_open_figure)
    pub fn close(&mut self) {
        if let Some(open) = self.figures.last_mut().filter(|open| !open.segments.is_empty()) {
            open.closed = true;
        }
    }

    /// 最後の輪郭が点だけなら捨てる。
    fn drop_lone_point(&mut self) {
        self.figures.pop_if(|last| last.segments.is_empty());
    }

    /// 記録を終えたパス (EndPath)。線の続かない最後の MoveToEx は入らない。
    fn finished(mut self) -> Path {
        self.drop_lone_point();
        Path { figures: self.figures }
    }
}

/// 記録を終えたパス。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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

    /// GetPath の点と型の番号。点は最も近い整数 (真ん中は大きい方) の装置の点。
    ///
    /// # 契約
    /// - 後: 28.4 の点を画素の 1/2 で切り上げたもの @test(points_round_to_the_nearest_pixel)
    #[must_use]
    pub fn points(&self) -> Vec<((i64, i64), u8)> {
        let near = |v: i32| floor_div(i64::from(v).saturating_add(8), 16);
        self.figures.iter().flat_map(Figure::points).map(|((x, y), kind)| ((near(x), near(y)), kind)).collect()
    }

    /// 曲線を折れ線にする (FlattenPath)。
    pub fn flatten(&mut self) {
        for figure in &mut self.figures {
            *figure = figure.flattened();
        }
    }
}

/// DC のパスの状態。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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
