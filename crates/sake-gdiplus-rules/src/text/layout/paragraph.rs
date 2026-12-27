//! 一つの段落を行に割り付ける。

use super::*;

impl Paragraph<'_> {
    /// 改行を含めた終わり。
    pub(super) fn end(&self) -> usize {
        self.letters.len().saturating_add(usize::from(self.feed))
    }

    /// `start` から `end` までの字の幅。`trailing` なら終わりの空白と改行も数える。
    ///
    /// # 契約
    /// - 後: 終わりの空白を除いた幅。印と空白だけなら 0 @test(sake::guests gdiplay::the_default_host_matches_windows)
    pub(super) fn width(&self, start: usize, end: usize, trailing: bool) -> i64 {
        let letters = self.letters.get(start..end.min(self.letters.len())).absent_default(Absent::PastEnd);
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
    pub(super) fn opens(&self, start: usize, at: usize) -> bool {
        let (before, after) = (self.letters.get(start..at).absent_default(Absent::PastEnd), self.letters.get(at..).absent_default(Absent::PastEnd));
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
    pub(super) fn cuts(&self, start: usize, at: usize) -> bool {
        let (before, after) = (self.letters.get(start..at).absent_default(Absent::PastEnd), self.letters.get(at..).absent_default(Absent::PastEnd));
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
    pub(super) fn forced(&self, start: usize, room: i64) -> usize {
        let rest = self.letters.get(start..).absent_default(Absent::PastEnd);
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
    pub(super) fn unhidden(&self, start: usize, end: usize) -> usize {
        let taken = self.letters.get(start..end).absent_default(Absent::PastEnd);
        match taken.iter().rposition(|letter| letter.role != Role::Hidden) {
            Some(last) => start.saturating_add(last).saturating_add(1),
            None => end,
        }
    }

    /// タブかアクセス キーの印があるか。
    pub(super) fn marked(&self) -> bool {
        self.letters.iter().any(|letter| matches!(letter.role, Role::Tab | Role::Mark))
    }

    /// `start` から始まる行の終わり。
    ///
    /// # 契約
    /// - 拒む: 折り返す段落にタブか印があれば `Marked`
    /// - 後: 残りが入れば段落の終わり。入らなければ、終わりの空白を除いて入る最も後ろの折り返せる所、無ければ [`Paragraph::forced`] @test(sake::guests gdiplay::the_default_host_matches_windows)
    pub(super) fn line_end(&self, start: usize, limit: Option<i64>) -> Result<usize, Untold> {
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
                return Ok(last.absent_with(Absent::NotFound, || self.forced(start, limit)));
            }
        }
        Ok(self.end())
    }

    /// `start` から始まる行を削った終わりと幅。`more` なら後ろに入らなかった行がある。
    ///
    /// # 契約
    /// - 拒む: 削る段落にタブか印があれば `Marked`、折り返さない行の終わりの空白も数えて削るなら `Trailing`、見えない字のある行を道の削り方で削るなら `Path`
    /// - 後: 入る行はそのまま。`more` なら点を置く。点の二倍が入らない幅には点を置かない @test(sake::guests gdiplay::the_default_host_matches_windows)
    pub(super) fn trim(&self, start: usize, more: bool) -> Result<(usize, i64), Untold> {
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
    pub(super) fn kept(&self, start: usize, room: i64, dotted: bool) -> usize {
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
            end = (start.saturating_add(1)..=end).rev().find(|at| self.cuts(start, *at)).absent(Absent::NotFound, end);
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
    pub(super) fn parts(&self, start: usize, at: usize, words: bool) -> bool {
        let after = self.letters.get(at..).absent_default(Absent::PastEnd);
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
    pub(super) fn shortened(&self, start: usize, room: i64) -> i64 {
        let (letters, end) = (self.letters, self.end());
        let solid = letters.iter().rposition(|letter| !(letter.blank() || letter.role == Role::Hidden)).map(|last| last.saturating_add(1)).absent(Absent::NotFound, 0);
        let advance = |at: usize| if at < solid { letters.get(at).map(|letter| letter.advance).absent(Absent::PastEnd, 0) } else { 0 };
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
            let half = room / 2;
            let middle = start.saturating_add(end.saturating_sub(start) / 2);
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
        let front = letters.get(start..kept).absent_default(Absent::PastEnd).iter().fold(0_i64, |x, letter| x.saturating_add(letter.advance));
        front.saturating_add(self.asked.dots.tracked).saturating_add(self.width(tail, end, false))
    }
}
