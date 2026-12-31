//! 文章を行に分け、入りきらない行を削る規則。長さは em を 2048 とする整数。
//!
//! guest/gdiplay.golden の全ての行と一致する。測っていない組み合わせは [`Untold`] で拒む。

#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};
use crate::text::kinds::Kind;

mod paragraph;

/// 字の、割り付けでの役。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Role {
    /// 行の幅に数える字と、その折り返しの種類。
    Ink(Kind),
    /// 空白。行の終わりでは幅に数えない。
    Space,
    /// アクセス キーの印の後ろの空白。行の終わりでも幅に数える。
    Held,
    /// 改行 (U+000A)。
    Feed,
    /// 見えない字 (U+000D)。
    Hidden,
    /// タブ。
    Tab,
    /// アクセス キーの印。
    Mark,
}

/// 割り付ける一字。
#[derive(Clone, Copy, Debug)]
pub struct Letter {
    /// 役。
    pub role: Role,
    /// 送り幅。役が [`Role::Ink`]・[`Role::Space`]・[`Role::Held`] の他なら 0。
    pub advance: i64,
    /// 字の間を広げない送り幅。
    pub untracked: i64,
    /// 道の区切り (`\`) か。
    pub separator: bool,
}

/// 同じ幅の字 `width` を `count` 個並べたもの。
#[derive(Clone, Copy, Debug)]
pub struct Repeated {
    /// 字一つの幅。
    pub width: i64,
    /// 個数。
    pub count: i64,
}

impl Repeated {
    /// 全体の幅。64 ビットを超えれば端の値。
    #[must_use]
    pub const fn total(self) -> i64 {
        self.width.saturating_mul(self.count)
    }
}

/// 削った所に置く点。
#[derive(Clone, Copy, Debug)]
pub struct Dots {
    /// 点を作る字の数 (`…` があれば 1、無ければ `.` の 3)。
    pub pieces: usize,
    /// 字の間を広げない幅。
    pub plain: i64,
    /// 字の間を広げた幅。
    pub tracked: i64,
}

/// タブの位置。
#[derive(Clone, Debug, Default)]
pub struct Tabs {
    /// 行の始まりからの位置 (前から順)。
    pub stops: Vec<i64>,
    /// 最後の間隔。その位置より後ろのタブは、この倍数に進む。0 以上。
    pub last: i64,
}

/// 削り方 (`StringTrimming`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trimming {
    /// 削らない。
    None,
    /// 字ごと。
    Character,
    /// 語ごと。
    Word,
    /// 字ごとに削って点を置く。
    EllipsisCharacter,
    /// 語ごとに削って点を置く。
    EllipsisWord,
    /// 中ほどを点に替える。
    EllipsisPath,
}

/// 割り付けの頼み。
#[derive(Clone, Debug)]
pub struct Asked {
    /// 行の幅の上限。
    pub limit: Option<i64>,
    /// 上限で折り返すか。
    pub wraps: bool,
    /// 入る行の数。限らなければ `None`。
    pub rows: Option<usize>,
    /// 削り方。
    pub trimming: Trimming,
    /// 行の終わりの空白と改行も幅に数えるか。
    pub trailing: bool,
    /// 改行の幅。
    pub newline: i64,
    /// 点。
    pub dots: Dots,
    /// タブの位置。
    pub tabs: Tabs,
}

/// 割り付けた答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fit {
    /// 最も広い行の幅。
    pub width: i64,
    /// 入った字の数。
    pub letters: usize,
    /// 入った行の数。
    pub lines: usize,
}

/// 入った一行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    /// 始めの字の、文章の中の番号。
    pub start: usize,
    /// 終わりの次の字の、文章の中の番号。
    pub end: usize,
    /// 幅。
    pub width: i64,
    /// 描くときに寄せる幅。点を置く行は、折り返しの段落の元の幅を含まない、残した字と点の幅。
    pub drawn: i64,
    /// 削った所に点を置くか。
    pub dotted: bool,
}

/// 測っていない組み合わせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Untold {
    /// 折り返すか削る段落の、タブかアクセス キーの印。
    Marked,
    /// 行の終わりの空白も数える、削った行。
    Trailing,
    /// 点を置く削り方での、一字も入らない幅。
    Narrow,
    /// 道の削り方での、二行目から後ろの行か、見えない字のある行。
    Path,
}

/// 一つの行: 段落の番号と、段落の中の始まりと終わり。
#[derive(Clone, Copy, Debug)]
struct Line {
    paragraph: usize,
    start: usize,
    end: usize,
}

/// 一つの段落。
struct Paragraph<'a> {
    /// 始めの字の、文章の中の番号。
    first: usize,
    /// 改行を除いた字。
    letters: &'a [Letter],
    /// 改行で終わるか。
    feed: bool,
    /// 頼み。
    asked: &'a Asked,
}

impl Letter {
    /// 行の終わりで幅に数えない空白か。
    fn blank(&self) -> bool {
        self.role == Role::Space
    }

    /// 字の種類。
    const fn kind(&self) -> Option<Kind> {
        match self.role {
            Role::Ink(kind) => Some(kind),
            Role::Space | Role::Held | Role::Feed | Role::Hidden | Role::Tab | Role::Mark => None,
        }
    }

    /// 折り返しの所を探すときに読み飛ばす字か。
    const fn passed(&self) -> bool {
        matches!(self.role, Role::Hidden | Role::Mark)
    }
}

impl Tabs {
    /// 位置 `at` のタブの後ろの位置。
    ///
    /// # 契約
    /// - 後: `at` より後ろの初めの位置。位置が尽きれば、最後の間隔の倍数。最後の間隔が 0 なら 1 だけ後ろ @kani(gdiplus_text_tabs) @test(sake::guests gdiplay::the_default_host_matches_windows)
    #[must_use]
    pub fn after(&self, at: i64) -> i64 {
        if let Some(stop) = self.stops.iter().find(|stop| at < **stop) {
            return *stop;
        }
        match at.checked_div(self.last) {
            Some(passed) => passed.saturating_add(1).saturating_mul(self.last),
            None => at.saturating_add(1),
        }
    }

    /// 位置 `x` から字 `letter` を置いた後ろの位置。
    ///
    /// # 契約
    /// - 後: タブは [`Tabs::after`]、他は送り幅だけ後ろ @test(sake::guests gdiplay::the_default_host_matches_windows)
    #[must_use]
    pub fn step(&self, x: i64, letter: &Letter) -> i64 {
        if letter.role == Role::Tab { self.after(x) } else { x.saturating_add(letter.advance) }
    }
}

impl Paragraph<'_> {

}

/// 字の並びを段落に分ける。
///
/// # 契約
/// - 後: 改行ごとの段落。改行で終わる並びの後ろに空の段落は無い @test(sake::guests gdiplay::the_default_host_matches_windows)
fn paragraphs<'a>(letters: &'a [Letter], asked: &'a Asked) -> Vec<Paragraph<'a>> {
    let mut found = Vec::new();
    let mut rest = letters;
    let mut first = 0_usize;
    while !rest.is_empty() {
        let feed = rest.iter().position(|letter| letter.role == Role::Feed);
        let count = feed.absent(Absent::NotFound, rest.len());
        found.push(Paragraph { first, letters: rest.get(..count).absent_default(Absent::PastEnd), feed: feed.is_some(), asked });
        rest = rest.get(count.saturating_add(1)..).absent_default(Absent::PastEnd);
        first = first.saturating_add(count).saturating_add(1);
    }
    found
}

/// 文章 `letters` を割り付ける。
///
/// # 契約
/// - 拒む: 測っていない組み合わせなら [`Untold`]
/// - 後: 入った行の数と字の数と最も広い行の幅、入った行の並び @test(every_short_text_is_laid_out) @test(sake::guests gdiplay::the_default_host_matches_windows) @test(sake::guests gdipmeas::the_default_host_matches_windows)
pub fn arrange(letters: &[Letter], asked: &Asked) -> Result<(Fit, Vec<Shown>), Untold> {
    let least = match asked.trimming {
        Trimming::None | Trimming::Character | Trimming::Word => None,
        Trimming::EllipsisCharacter | Trimming::EllipsisWord => Some(asked.dots.plain.saturating_mul(2)),
        Trimming::EllipsisPath => Some(asked.dots.plain),
    };
    if let (Some(least), Some(limit)) = (least, asked.limit)
        && limit >= least
        && letters.iter().any(|letter| letter.advance > limit)
    {
        return Err(Untold::Narrow);
    }
    let paragraphs = paragraphs(letters, asked);
    let mut lines = Vec::new();
    for (index, paragraph) in paragraphs.iter().enumerate() {
        let mut start = 0;
        while start < paragraph.end() {
            let end = paragraph.line_end(start, asked.limit.filter(|_| asked.wraps))?;
            lines.push(Line { paragraph: index, start, end });
            start = end;
        }
    }
    let rows = asked.rows.absent(Absent::Omitted, lines.len()).min(lines.len());
    let mut fit = Fit { width: 0, letters: 0, lines: rows };
    let mut shown = Vec::with_capacity(rows);
    for (row, line) in lines.iter().take(rows).enumerate() {
        let Some(paragraph) = paragraphs.get(line.paragraph) else { continue };
        let more = row.saturating_add(1) == rows && rows < lines.len();
        let natural = paragraph.width(line.start, line.end, asked.trailing);
        let (end, width, trimmed) = if asked.trimming == Trimming::None || (asked.wraps && !more) {
            (line.end, natural, natural)
        } else if asked.wraps && row > 0 && asked.trimming == Trimming::EllipsisPath {
            return Err(Untold::Path);
        } else if asked.wraps {
            let (end, width) = paragraph.trim(line.start, true)?;
            (end, if asked.trimming == Trimming::EllipsisPath { width } else { width.max(natural) }, width)
        } else {
            let (end, width) = paragraph.trim(line.start, false)?;
            (end, width, width)
        };
        let start = paragraph.first.saturating_add(line.start);
        let dotted = least.is_some() && (end, width) != (line.end, natural);
        let drawn = if dotted { trimmed } else { width };
        shown.push(Shown { start, end: paragraph.first.saturating_add(end), width, drawn, dotted });
        fit.width = fit.width.max(width);
        fit.letters = fit.letters.saturating_add(end.saturating_sub(line.start));
    }
    Ok((fit, shown))
}
