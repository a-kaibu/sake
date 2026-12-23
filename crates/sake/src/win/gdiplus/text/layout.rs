//! 文章を行に分け、入りきらない行を削る規則。長さは em を 2048 とする整数。
//!
//! guest/gdiplay.golden の全ての行と一致する。測っていない組み合わせは [`Untold`] で拒む。

#[cfg(test)]
mod tests;

use crate::win::gdiplus::text::kinds::Kind;

/// 字の、割り付けでの役。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) enum Role {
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
pub(super) struct Letter {
    /// 役。
    pub(super) role: Role,
    /// 送り幅。役が [`Role::Ink`]・[`Role::Space`]・[`Role::Held`] の他なら 0。
    pub(super) advance: i64,
    /// 字の間を広げない送り幅。
    pub(super) untracked: i64,
    /// 道の区切り (`\`) か。
    pub(super) separator: bool,
}

/// 削った所に置く点。
#[derive(Clone, Copy, Debug)]
pub(super) struct Dots {
    /// 点を作る字の数 (`…` があれば 1、無ければ `.` の 3)。
    pub(super) pieces: usize,
    /// 字の間を広げない幅。
    pub(super) plain: i64,
    /// 字の間を広げた幅。
    pub(super) tracked: i64,
}

/// タブの位置。
#[derive(Clone, Debug, Default)]
pub(super) struct Tabs {
    /// 行の始まりからの位置 (前から順)。
    pub(super) stops: Vec<i64>,
    /// 最後の間隔。その位置より後ろのタブは、この倍数に進む。0 以上。
    pub(super) last: i64,
}

/// 削り方 (`StringTrimming`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Trimming {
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
pub(super) struct Asked {
    /// 行の幅の上限。
    pub(super) limit: Option<i64>,
    /// 上限で折り返すか。
    pub(super) wraps: bool,
    /// 入る行の数。限らなければ `None`。
    pub(super) rows: Option<usize>,
    /// 削り方。
    pub(super) trimming: Trimming,
    /// 行の終わりの空白と改行も幅に数えるか。
    pub(super) trailing: bool,
    /// 改行の幅。
    pub(super) newline: i64,
    /// 点。
    pub(super) dots: Dots,
    /// タブの位置。
    pub(super) tabs: Tabs,
}

/// 割り付けた答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Fit {
    /// 最も広い行の幅。
    pub(super) width: i64,
    /// 入った字の数。
    pub(super) letters: usize,
    /// 入った行の数。
    pub(super) lines: usize,
}

/// 入った一行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shown {
    /// 始めの字の、文章の中の番号。
    pub(super) start: usize,
    /// 終わりの次の字の、文章の中の番号。
    pub(super) end: usize,
    /// 幅。
    pub(super) width: i64,
    /// 削った所に点を置くか。
    pub(super) dotted: bool,
}

/// 測っていない組み合わせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Untold {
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
    ///
    /// # 契約
    /// - 後: 役が [`Role::Space`] なら真
    fn blank(&self) -> bool {
        self.role == Role::Space
    }

    /// 字の種類。
    ///
    /// # 契約
    /// - 拒む: 役が [`Role::Ink`] でなければ `None`
    /// - 後: その種類
    const fn kind(&self) -> Option<Kind> {
        match self.role {
            Role::Ink(kind) => Some(kind),
            Role::Space | Role::Held | Role::Feed | Role::Hidden | Role::Tab | Role::Mark => None,
        }
    }

    /// 折り返しの所を探すときに読み飛ばす字か。
    ///
    /// # 契約
    /// - 後: 見えない字とアクセス キーの印なら真
    const fn passed(&self) -> bool {
        matches!(self.role, Role::Hidden | Role::Mark)
    }
}

impl Tabs {
    /// 位置 `at` のタブの後ろの位置。
    ///
    /// # 契約
    /// - 後: `at` より後ろの初めの位置。位置が尽きれば、最後の間隔の倍数。最後の間隔が 0 なら 1 だけ後ろ @kani(gdiplus_text_tabs) @test(sake::guests gdiplay::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Self, i64) -> i64)]
    pub(super) fn after(&self, at: i64) -> i64 {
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
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Self, i64, &Letter) -> i64)]
    pub(super) fn step(&self, x: i64, letter: &Letter) -> i64 {
        if letter.role == Role::Tab { self.after(x) } else { x.saturating_add(letter.advance) }
    }
}

impl Paragraph<'_> {
    /// 改行を含めた終わり。
    ///
    /// # 契約
    /// - 後: 改行があれば字の数に 1 を足した数、無ければ字の数
    ///
    /// 篩型で絞らない: 字の数はどの値でも
    #[flux_rs::spec(fn(&Self) -> usize)]
    fn end(&self) -> usize {
        self.letters.len().saturating_add(usize::from(self.feed))
    }

    /// `start` から `end` までの字の幅。`trailing` なら終わりの空白と改行も数える。
    ///
    /// # 契約
    /// - 後: 終わりの空白を除いた幅。印と空白だけなら 0 @test(sake::guests gdiplay::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲の外の字は無い)
    #[flux_rs::spec(fn(&Self, usize, usize, bool) -> i64)]
    fn width(&self, start: usize, end: usize, trailing: bool) -> i64 {
        let letters = self.letters.get(start..end.min(self.letters.len())).unwrap_or(&[]);
        let marked = letters.first().is_some_and(|letter| letter.role == Role::Mark);
        if marked && !trailing && letters.iter().skip(1).all(|letter| matches!(letter.role, Role::Space | Role::Held)) {
            // 印だけの行は、字が一つなら印の幅 (0)、空白が続けばその空白も数えない。
            return 0;
        }
        let mut x = 0_i64;
        let mut seen = 0;
        for letter in letters {
            x = self.asked.tabs.step(x, letter);
            if trailing || !(letter.blank() || letter.role == Role::Hidden) {
                seen = x;
            }
        }
        if trailing && end > self.letters.len() { x.saturating_add(self.asked.newline) } else { seen }
    }

    /// 行の始まり `start` より後ろの、字 `at` の前で折り返せるか。
    ///
    /// # 契約
    /// - 後: 空白の後ろか、種類の組が許す所なら真。空白の前と、見えない字の後ろでは折り返さない。ダッシュの後ろだけは空白の前でも折り返す @test(sake::guests gdiplay::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲の外の字は無い)
    #[flux_rs::spec(fn(&Self, usize, usize) -> bool)]
    fn opens(&self, start: usize, at: usize) -> bool {
        let (before, after) = (self.letters.get(start..at).unwrap_or(&[]), self.letters.get(at..).unwrap_or(&[]));
        let (Some(last), Some(first)) = (before.last(), after.first()) else { return false };
        if first.blank() && last.kind() == Some(Kind::Dash) {
            return true;
        }
        if first.blank() || first.role == Role::Held || last.passed() {
            return false;
        }
        let Some(next) = after.iter().find(|letter| !letter.passed()) else { return false };
        let Some(next) = next.kind() else { return false };
        let mut spaced = false;
        for letter in before.iter().rev() {
            match letter.role {
                Role::Space | Role::Held => spaced = true,
                Role::Hidden | Role::Mark => {}
                Role::Tab | Role::Feed => return false,
                Role::Ink(kind) => return kind.splits(next, spaced),
            }
        }
        spaced && next.follows_blank()
    }

    /// 字ごとに削るとき、字 `at` の前で切れるか。`start` は行の始まり。
    ///
    /// # 契約
    /// - 後: 改行しない空白の両側と、ダッシュの前では切らない (空白を挟んでも改行しない空白とは切り離さない)。ダッシュの後ろでは切る @test(sake::guests gdiplay::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲の外の字は無い)
    #[flux_rs::spec(fn(&Self, usize, usize) -> bool)]
    fn cuts(&self, start: usize, at: usize) -> bool {
        let (before, after) = (self.letters.get(start..at).unwrap_or(&[]), self.letters.get(at..).unwrap_or(&[]));
        let adjacent = before.last().zip(after.first()).filter(|(last, first)| !last.blank() && !first.blank());
        if let Some((last, first)) = adjacent {
            if last.kind() == Some(Kind::Dash) {
                return true;
            }
            if first.kind() == Some(Kind::Dash) {
                return false;
            }
        }
        let next = after.iter().find(|letter| !letter.blank());
        let previous = before.iter().rev().find(|letter| !letter.blank());
        let glued = |letter: Option<&Letter>| letter.and_then(Letter::kind) == Some(Kind::Glue);
        next.is_none() || !(glued(next) || glued(previous))
    }

    /// `start` から、幅 `room` に字ごとに入るだけ入れた終わり。
    ///
    /// # 契約
    /// - 後: 見える字を少なくとも一つ入れる。残りが見えない字だけなら段落の終わり @test(sake::guests gdiplay::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置と幅はどの値でも (範囲の外の字は無い)
    #[flux_rs::spec(fn(&Self, usize, i64) -> usize)]
    fn forced(&self, start: usize, room: i64) -> usize {
        let rest = self.letters.get(start..).unwrap_or(&[]);
        let mut x = 0;
        let mut seen = false;
        let mut taken = 0_usize;
        for letter in rest {
            x = self.asked.tabs.step(x, letter);
            if x > room && seen {
                break;
            }
            seen |= letter.role != Role::Hidden;
            taken = taken.saturating_add(1);
        }
        if rest.iter().skip(taken).all(|letter| letter.role == Role::Hidden) {
            return self.end();
        }
        self.unhidden(start, start.saturating_add(taken))
    }

    /// 終わり `end` を、その前の見えない字の前へ戻す。
    ///
    /// # 契約
    /// - 後: `start` からの字が全て見えないなら `end` のまま @test(sake::guests gdiplay::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲の外の字は無い)
    #[flux_rs::spec(fn(&Self, usize, usize) -> usize)]
    fn unhidden(&self, start: usize, end: usize) -> usize {
        let taken = self.letters.get(start..end).unwrap_or(&[]);
        match taken.iter().rposition(|letter| letter.role != Role::Hidden) {
            Some(last) => start.saturating_add(last).saturating_add(1),
            None => end,
        }
    }

    /// タブかアクセス キーの印があるか。
    ///
    /// # 契約
    /// - 後: 役がタブか印の字があれば真
    fn marked(&self) -> bool {
        self.letters.iter().any(|letter| matches!(letter.role, Role::Tab | Role::Mark))
    }

    /// `start` から始まる行の終わり。
    ///
    /// # 契約
    /// - 拒む: 折り返す段落にタブか印があれば `Marked`
    /// - 後: 残りが入れば段落の終わり。入らなければ、終わりの空白を除いて入る最も後ろの折り返せる所、無ければ [`Paragraph::forced`] @test(sake::guests gdiplay::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置と幅はどの値でも (範囲の外の字は無い)
    #[flux_rs::spec(fn(&Self, usize, Option<i64>) -> Result<usize, Untold>)]
    fn line_end(&self, start: usize, limit: Option<i64>) -> Result<usize, Untold> {
        let Some(limit) = limit else { return Ok(self.end()) };
        if self.marked() {
            return if self.width(start, self.letters.len(), false) <= limit { Ok(self.end()) } else { Err(Untold::Marked) };
        }
        let mut x = 0;
        let mut ink = 0;
        let mut last = None;
        for (at, letter) in self.letters.iter().enumerate().skip(start) {
            if at > start && self.opens(start, at) {
                last = Some(at);
            }
            x = self.asked.tabs.step(x, letter);
            if letter.kind().is_some() {
                ink = x;
            }
            if ink > limit {
                return Ok(last.unwrap_or_else(|| self.forced(start, limit)));
            }
        }
        Ok(self.end())
    }

    /// `start` から始まる行を削った終わりと幅。`more` なら後ろに入らなかった行がある。
    ///
    /// # 契約
    /// - 拒む: 削る段落にタブか印があれば `Marked`、折り返さない行の終わりの空白も数えて削るなら `Trailing`、見えない字のある行を道の削り方で削るなら `Path`
    /// - 後: 入る行はそのまま。`more` なら点を置く。点の二倍が入らない幅には点を置かない @test(sake::guests gdiplay::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲の外の字は無い)
    #[flux_rs::spec(fn(&Self, usize, bool) -> Result<(usize, i64), Untold>)]
    fn trim(&self, start: usize, more: bool) -> Result<(usize, i64), Untold> {
        let (stop, trailing, dots) = (self.letters.len(), self.asked.trailing, self.asked.dots.plain);
        let dotted = matches!(self.asked.trimming, Trimming::EllipsisCharacter | Trimming::EllipsisWord);
        let whole = self.width(start, self.end(), trailing);
        let Some(limit) = self.asked.limit else { return Ok((self.end(), if more && dotted { whole.saturating_add(dots) } else { whole })) };
        let fits = self.width(start, stop, trailing) <= limit;
        if !fits && self.marked() {
            return Err(Untold::Marked);
        }
        if !fits && trailing && !self.asked.wraps {
            return Err(Untold::Trailing);
        }
        if self.asked.trimming == Trimming::EllipsisPath {
            if fits || limit < dots {
                return Ok((self.end(), whole));
            }
            if self.letters.iter().skip(start).any(|letter| letter.role == Role::Hidden) {
                return Err(Untold::Path);
            }
            return if trailing { Err(Untold::Trailing) } else { Ok((self.end(), self.shortened(start, limit.saturating_sub(dots)))) };
        }
        let dotted = dotted && limit >= dots.saturating_mul(2);
        if fits && !(more && dotted) {
            return Ok((self.end(), whole));
        }
        let dots = if dotted { dots } else { 0 };
        let room = limit.saturating_sub(dots);
        let ink = self.width(start, stop, false);
        if ink <= room {
            return Ok((self.end(), ink.saturating_add(dots)));
        }
        if self.marked() {
            return Err(Untold::Marked);
        }
        let end = self.kept(start, room, dotted);
        Ok((end, self.width(start, end, false).saturating_add(dots)))
    }

    /// 幅 `room` に入らない、`start` からの字のうち残す終わり。`dotted` なら後ろに点を置く。
    ///
    /// # 契約
    /// - 前: `start` からの字は `room` に入らず、タブと印は無い @caller
    /// - 後: 語ごとなら入る最も後ろの折り返せる所。無いか字ごとなら入るだけの字で、少なくとも一つ @test(sake::guests gdiplay::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置と幅はどの値でも (範囲の外の字は無い)
    #[flux_rs::spec(fn(&Self, usize, i64, bool) -> usize)]
    fn kept(&self, start: usize, room: i64, dotted: bool) -> usize {
        let words = matches!(self.asked.trimming, Trimming::Word | Trimming::EllipsisWord);
        let (mut x, mut ink) = (0, 0);
        let mut last = None;
        let mut end = self.letters.len();
        for (at, letter) in self.letters.iter().enumerate().skip(start) {
            if words && at > start && self.opens(start, at) {
                last = Some(at);
            }
            x = self.asked.tabs.step(x, letter);
            if letter.kind().is_some() {
                ink = x;
            }
            // 幅を越える空白は、後ろの字と切り離せるときだけ残す。
            if ink > room || (letter.blank() && x > room && !self.parts(start, at, words)) {
                end = at;
                break;
            }
        }
        if let Some(last) = last {
            return last;
        }
        if !words {
            end = (start.saturating_add(1)..=end).rev().find(|at| self.cuts(start, *at)).unwrap_or(end);
        }
        if dotted {
            return end.max(start.saturating_add(1));
        }
        let forced = self.forced(start, room);
        let seen = self.letters.get(start..end).is_some_and(|taken| taken.iter().any(|letter| letter.role != Role::Hidden));
        if forced == self.end() || !seen { forced } else { self.unhidden(start, end) }
    }

    /// 字 `at` からの空白の後ろの字を、行 `start` から切り離せるか。`words` なら語ごと。
    ///
    /// # 契約
    /// - 後: 後ろに字が無ければ真。語ごとなら [`Paragraph::opens`]、字ごとなら [`Paragraph::cuts`] @test(sake::guests gdiplay::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲の外の字は無い)
    #[flux_rs::spec(fn(&Self, usize, usize, bool) -> bool)]
    fn parts(&self, start: usize, at: usize, words: bool) -> bool {
        let after = self.letters.get(at..).unwrap_or(&[]);
        match after.iter().position(|letter| !letter.blank()) {
            Some(blanks) if words => self.opens(start, at.saturating_add(blanks)),
            Some(blanks) => self.cuts(start, at.saturating_add(blanks)),
            None => true,
        }
    }

    /// 中ほどを点に替えて、点の他が幅 `room` に収まるようにした行の幅。
    ///
    /// # 契約
    /// - 後: 最後の `\` から後ろが入れば、後ろを残して頭から入るだけの字。他は頭と終わりから半分の幅ずつで、中ほどの字を少なくとも点の数だけ替える @test(sake::guests gdiplay::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置と幅はどの値でも (範囲の外の字は無い)
    #[flux_rs::spec(fn(&Self, usize, i64) -> i64)]
    fn shortened(&self, start: usize, room: i64) -> i64 {
        let (letters, end) = (self.letters, self.end());
        let solid = letters.iter().rposition(|letter| !(letter.blank() || letter.role == Role::Hidden)).map_or(0, |last| last.saturating_add(1));
        let advance = |at: usize| if at < solid { letters.get(at).map_or(0, |letter| letter.advance) } else { 0 };
        let head = |most: usize, room: i64| {
            let mut x = 0_i64;
            for at in start..most {
                let next = x.saturating_add(advance(at));
                if next > room {
                    return at;
                }
                x = next;
            }
            most.max(start)
        };
        let separator = letters.iter().rposition(|letter| letter.separator).filter(|at| *at >= start);
        let name = separator.map(|at| (at, (at..end).fold(0_i64, |x, at| x.saturating_add(advance(at)))));
        let (kept, tail) = if let Some((at, width)) = name.filter(|(_, width)| *width <= room) {
            (head(at, room.saturating_sub(width)), at)
        } else {
            let half = room.checked_div(2).unwrap_or(0);
            let middle = start.saturating_add(end.saturating_sub(start).checked_div(2).unwrap_or(0));
            let pieces = self.asked.dots.pieces;
            let mut tail = end;
            let mut x = 0_i64;
            while let Some(at) = tail.checked_sub(1).filter(|_| tail > middle.saturating_add(pieces)) {
                x = x.saturating_add(advance(at));
                if x > half {
                    break;
                }
                tail = at;
            }
            (head(middle.saturating_sub(pieces), half), tail)
        };
        let front = letters.get(start..kept).unwrap_or(&[]).iter().fold(0_i64, |x, letter| x.saturating_add(letter.advance));
        front.saturating_add(self.asked.dots.tracked).saturating_add(self.width(tail, end, false))
    }
}

/// 字の並びを段落に分ける。
///
/// # 契約
/// - 後: 改行ごとの段落。改行で終わる並びの後ろに空の段落は無い @test(sake::guests gdiplay::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&[Letter], &Asked) -> Vec<Paragraph>)]
fn paragraphs<'a>(letters: &'a [Letter], asked: &'a Asked) -> Vec<Paragraph<'a>> {
    let mut found = Vec::new();
    let mut rest = letters;
    let mut first = 0_usize;
    while !rest.is_empty() {
        let feed = rest.iter().position(|letter| letter.role == Role::Feed);
        let count = feed.unwrap_or(rest.len());
        found.push(Paragraph { first, letters: rest.get(..count).unwrap_or(&[]), feed: feed.is_some(), asked });
        rest = rest.get(count.saturating_add(1)..).unwrap_or(&[]);
        first = first.saturating_add(count).saturating_add(1);
    }
    found
}

/// 文章 `letters` を割り付ける。
///
/// # 契約
/// - 拒む: 測っていない組み合わせなら [`Untold`]
/// - 後: 入った行の数と字の数と最も広い行の幅、入った行の並び @test(every_short_text_is_laid_out) @test(sake::guests gdiplay::the_default_host_matches_windows) @test(sake::guests gdipmeas::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長さはどの値でも
#[flux_rs::spec(fn(&[Letter], &Asked) -> Result<(Fit, Vec<Shown>), Untold>)]
pub(super) fn arrange(letters: &[Letter], asked: &Asked) -> Result<(Fit, Vec<Shown>), Untold> {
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
    let rows = asked.rows.unwrap_or(lines.len()).min(lines.len());
    let mut fit = Fit { width: 0, letters: 0, lines: rows };
    let mut shown = Vec::with_capacity(rows);
    for (row, line) in lines.iter().take(rows).enumerate() {
        let Some(paragraph) = paragraphs.get(line.paragraph) else { continue };
        let more = row.saturating_add(1) == rows && rows < lines.len();
        let natural = paragraph.width(line.start, line.end, asked.trailing);
        let (end, width) = if asked.trimming == Trimming::None || (asked.wraps && !more) {
            (line.end, natural)
        } else if asked.wraps && row > 0 && asked.trimming == Trimming::EllipsisPath {
            return Err(Untold::Path);
        } else if asked.wraps {
            let (end, width) = paragraph.trim(line.start, true)?;
            (end, if asked.trimming == Trimming::EllipsisPath { width } else { width.max(natural) })
        } else {
            paragraph.trim(line.start, false)?
        };
        let start = paragraph.first.saturating_add(line.start);
        let dotted = least.is_some() && (end, width) != (line.end, natural);
        shown.push(Shown { start, end: paragraph.first.saturating_add(end), width, dotted });
        fit.width = fit.width.max(width);
        fit.letters = fit.letters.saturating_add(end.saturating_sub(line.start));
    }
    Ok((fit, shown))
}
