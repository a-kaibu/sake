//! 複数行の入力欄の並べ方: 行の分け方、文字の升の位置、棒の範囲、書式の長方形。升の高さと余白は日本語版 Windows 実機 (808、
//! guest/wizmemo.ja-golden) で測った。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_geom::{Point, Rect, Size};
use sake_num::{Absent, OrAbsent};
use sake_raster::gdi::region::Area;

use crate::bar::Extent;

/// 升の高さ (行の間隔)。
pub const CELL: i32 = 12;
/// 行の終わり。
pub const LINE_END: [u16; 2] = [0x0D, 0x0A];

/// 一つの行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    /// 始めの文字の位置。
    pub head: usize,
    /// 行の終わりを除いた文字の数。
    pub count: usize,
}

impl Line {
    /// 行の終わりの位置 (最後の文字の次)。
    ///
    /// # 契約
    /// - 拒む: 桁あふれは `None`
    /// - 後: 始め + 数 @test(every_position_is_placed)
    ///
    /// 篩型で絞らない: 位置はどの値でも (桁あふれは断る)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Option<usize>)]
    pub const fn end(self) -> Option<usize> {
        self.head.checked_add(self.count)
    }
}

/// 欄の文字を行に分けたもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sheet {
    /// 欄の文字。
    pub letters: Vec<u16>,
    /// 文字ごとの幅。
    pub widths: Vec<i32>,
    /// 行 (少なくとも一つ)。
    pub lines: Vec<Line>,
}

/// 文字 `letters` の行。
///
/// # 契約
/// - 拒む: CR LF の他の制御の文字 (並べ方を測っていない) があれば `None`
/// - 後: CR LF で分けた行で、終わりが CR LF なら最後は何も無い行 @test(lines_end_at_every_pair) @test(lines_join_back_to_the_letters)
///
/// 篩型で絞らない: 文字はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(&[u16]) -> Option<Vec<Line>>)]
pub fn lines(letters: &[u16]) -> Option<Vec<Line>> {
    let mut lines = Vec::new();
    let mut head = 0usize;
    loop {
        let rest = letters.get(head..)?;
        let end = rest.array_windows::<2>().position(|pair| *pair == LINE_END);
        let count = end.absent(Absent::NotFound, rest.len());
        if rest.get(..count)?.iter().any(|letter| *letter < 0x20) {
            return None;
        }
        lines.push(Line { head, count });
        if end.is_none() {
            return Some(lines);
        }
        head = head.checked_add(count)?.checked_add(LINE_END.len())?;
    }
}

impl Sheet {
    /// 位置 `at` の文字のある行の番号。
    ///
    /// # 契約
    /// - 後: 始めの位置が `at` 以下の最後の行。文字の後ろなら最後の行 @test(every_position_is_placed)
    ///
    /// 篩型で絞らない: 位置はどの値でも (比べるだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self, usize) -> usize)]
    pub fn line_at(&self, at: usize) -> usize {
        self.lines.iter().rposition(|line| line.head <= at).absent(Absent::NotFound, 0)
    }

    /// 位置 `at` の、行の中の左端。
    ///
    /// # 契約
    /// - 拒む: 行の終わりの文字と桁あふれは `None`
    /// - 後: 行の始めからそこまでの文字の幅の和 @test(every_position_is_placed)
    ///
    /// 篩型で絞らない: 位置はどの値でも (表を引くだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self, usize) -> Option<i32>)]
    pub fn left_of(&self, at: usize) -> Option<i32> {
        let line = self.lines.get(self.line_at(at))?;
        if at > line.end()? {
            return None;
        }
        self.widths.get(line.head..at)?.iter().try_fold(0i32, |x, width| x.checked_add(*width))
    }

    /// 横と縦の棒の範囲。
    ///
    /// # 契約
    /// - 拒む: 桁あふれは `None`
    /// - 後: 横は一番長い行の幅まで、縦は最後の行の番号までで、ページはどちらも全体 @test(the_bars_cover_the_widest_line_and_every_line)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Option<[Extent; 2]>)]
    pub fn extents(&self) -> Option<[Extent; 2]> {
        let whole = |max: u32| Some(Extent { max, page: max.checked_add(1)? });
        Some([whole(u32::try_from(self.widest()?).ok()?)?, whole(u32::try_from(self.lines.len()).ok()?.checked_sub(1)?)?])
    }

    /// 一番長い行の幅。
    ///
    /// # 契約
    /// - 拒む: 桁あふれは `None`
    /// - 後: 行の幅の最大で、0 以上 @test(the_bars_cover_the_widest_line_and_every_line)
    ///
    /// 篩型で絞らない: 幅はどの値でも (桁あふれは断る)
    #[flux_rs::spec(fn(&Self) -> Option<i32>)]
    fn widest(&self) -> Option<i32> {
        let mut widest = 0i32;
        for line in &self.lines {
            widest = widest.max(self.left_of(line.end()?)?);
        }
        Some(widest)
    }

    /// 全ての行が、書式の長方形 `format` に送らずに入るか。
    ///
    /// # 契約
    /// - 拒む: 桁あふれは `None`
    /// - 後: 一番長い行の幅が長方形の幅以下で、行の数 × [`CELL`] が高さ以下なら真 @test(the_text_fits_only_within_the_format)
    ///
    /// 篩型で絞らない: 長方形はどの値でも (飽和する)
    #[must_use]
    #[flux_rs::spec(fn(&Self, Rect<i32>) -> Option<bool>)]
    pub fn fits(&self, Rect { left, top, right, bottom }: Rect<i32>) -> Option<bool> {
        let tall = i32::try_from(self.lines.len()).ok()?.checked_mul(CELL)?;
        Some(self.widest()? <= right.saturating_sub(left) && tall <= bottom.saturating_sub(top))
    }

    /// 余白 `margins` の欄の、位置 `at` の文字の升の左上。
    ///
    /// # 契約
    /// - 拒む: [`Sheet::left_of`] の拒むものは `None`
    /// - 後: 左の余白の 1 右から文字の幅だけ右で、1 から行ごとに [`CELL`] ずつ下 @test(every_position_is_placed)
    ///
    /// 篩型で絞らない: 余白と位置はどの値でも (表を引くだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self, u32, usize) -> Option<Point<i32>>)]
    pub fn spot(&self, margins: u32, at: usize) -> Option<Point<i32>> {
        let left = i32::try_from(margins & 0xFFFF).ok()?.checked_add(1)?;
        let line = i32::try_from(self.line_at(at)).ok()?;
        Some(Point { x: left.checked_add(self.left_of(at)?)?, y: line.checked_mul(CELL)?.checked_add(1)? })
    }
}

/// 大きさ `size` のクライアントの、余白 `margins` の欄の書式の長方形 (左・上・右・下)。
///
/// # 契約
/// - 拒む: 高さか幅の残らない欄は `None`
/// - 後: 1 の内側から、左右の余白を除いたもの @kani(user_memo_format)
///
/// 篩型で絞らない: 大きさはどの値でも (入らないものは断る)
#[must_use]
#[flux_rs::spec(fn(Size<i32>, u32) -> Option<[i32; 4]>)]
pub const fn format(size: Size<i32>, margins: u32) -> Option<[i32; 4]> {
    let left = (margins & 0xFFFF).cast_signed().saturating_add(1);
    let right = size.width.saturating_sub(1).saturating_sub((margins >> 16).cast_signed());
    let bottom = size.height.saturating_sub(1);
    if left < right && 1 < bottom { Some([left, 1, right, bottom]) } else { None }
}

/// 大きさ `client` のクライアントの、縁の 1 の内側。
///
/// # 契約
/// - 後: 四辺を 1 ずつ内側にした長方形 @test(the_inside_is_one_within_every_edge)
///
/// 篩型で絞らない: 大きさはどの値でも (飽和する)
#[must_use]
#[flux_rs::spec(fn(Size<i64>) -> Area)]
pub const fn inside(client: Size<i64>) -> Area {
    Area { left: 1, top: 1, right: client.width.saturating_sub(1), bottom: client.height.saturating_sub(1) }
}

/// 升の左上が `from` の行の、升の左上が `to` の行の終わりまでの、選びの塗り。
///
/// # 契約
/// - 後: 上端は `from` で高さは [`CELL`]、右は行の終わりの 1 右 @test(the_highlight_reaches_one_past_the_end)
///
/// 篩型で絞らない: 座標はどの値でも (飽和する)
#[must_use]
#[flux_rs::spec(fn(Point<i32>, Point<i32>) -> Area)]
pub fn highlight(from: Point<i32>, to: Point<i32>) -> Area {
    let (left, top) = (i64::from(from.x), i64::from(from.y));
    Area { left, top, right: i64::from(to.x).saturating_add(1), bottom: top.saturating_add(i64::from(CELL)) }
}
