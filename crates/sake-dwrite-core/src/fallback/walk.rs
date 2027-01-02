//! 渡す側の答えた文字列を尋ねた順に辿る読み方。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::step;

use crate::units::{Reach, character};

/// 読む途中で止まる理由。
#[derive(Debug)]
pub enum Halt {
    /// 範囲の初めから数えたこの位置の文字列を、渡す側に尋ねる。
    Text(usize),
    /// 地域の名前を、渡す側に尋ねる。
    Locale,
    /// 続けられない。
    Stop(step::Halt),
}

impl From<step::Halt> for Halt {
    /// 続けられない理由を包む。
    fn from(halt: step::Halt) -> Self {
        Self::Stop(halt)
    }
}

/// 範囲の初めの文字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct First {
    /// 文字。
    pub point: u32,
    /// 単位の数。
    pub width: usize,
}

/// 渡す側の答えた文字列を、尋ねた順に辿る。答えが足りなくなったら [`Halt::Text`] で止まり、答えを足して初めから辿り直す。
///
/// 位置は範囲の初めから数える。複製できない: 複製すると同じ答えを二度使えてしまう ([`Walk::ahead`] が先読みをする)。
#[derive(Debug)]
pub struct Walk<'a> {
    /// まだ使っていない答え。
    answers: &'a [Vec<u16>],
    /// 持っている単位。
    window: &'a [u16],
    /// 持っている単位の初めの位置。
    from: usize,
    /// 範囲の長さ。
    length: usize,
    /// 初めの答えが範囲を全て持つか。
    whole: bool,
}

impl<'a> Walk<'a> {
    /// `length` 単位の範囲を、答え `answers` で辿り始める。
    ///
    /// # 契約
    /// - 拒む: 答えが無ければ初めの位置の [`Halt::Text`]
    /// - 後: 初めの答えが範囲を全て持てばそれだけを使う。他は初めから尋ね直す @test(a_source_is_asked_as_windows_asks)
    pub fn new(answers: &'a [Vec<u16>], length: usize) -> Result<Self, Halt> {
        let (first, rest) = answers.split_first().ok_or(Halt::Text(0))?;
        let whole = first.len() >= length;
        Ok(Self { answers: rest, window: if whole { first } else { &[] }, from: 0, length, whole })
    }

    /// `pass` に先を読ませ、持っている単位だけを元に戻す。使った答えは戻さない (渡す側は先読みの後にもう一度尋ねられる)。
    ///
    /// # 契約
    /// - 拒む: `pass` が拒めばその理由
    /// - 後: `pass` の答え @test(a_source_is_asked_as_windows_asks)
    #[flux_rs::spec(fn(&mut Self, _) -> Result<T, Halt>)]
    pub fn ahead<T>(&mut self, pass: impl FnOnce(&mut Self) -> Result<T, Halt>) -> Result<T, Halt> {
        let mut ahead = Self { answers: self.answers, window: self.window, from: self.from, length: self.length, whole: self.whole };
        let answer = pass(&mut ahead)?;
        self.answers = ahead.answers;
        Ok(answer)
    }

    /// 位置 `at` の答えを取る。
    ///
    /// # 契約
    /// - 拒む: 答えが無ければその位置の [`Halt::Text`]
    /// - 後: 持っている単位は、次の答え @test(a_source_is_asked_as_windows_asks)
    #[flux_rs::spec(fn(&mut Self, usize) -> Result<(), Halt>)]
    fn fetch(&mut self, at: usize) -> Result<(), Halt> {
        let (next, rest) = self.answers.split_first().ok_or(Halt::Text(at))?;
        self.answers = rest;
        self.window = next;
        self.from = at;
        Ok(())
    }

    /// 位置 `at` の文字と、その単位の数。
    ///
    /// # 契約
    /// - 拒む: 答えが足りなければ [`Halt::Text`]
    /// - 後: 持っている残りが二つより短ければ `at` から尋ね直し、答えが一つだけで範囲が続けば次の位置も尋ねる。範囲の終わりなら `None` @test(a_source_is_asked_as_windows_asks)
    /// - 失敗: 変えうる self — 答えを取った後で止まる
    #[flux_rs::spec(fn(&mut Self, usize) -> Result<Option<(u32, usize)>, Halt>)]
    pub fn at(&mut self, at: usize) -> Result<Option<(u32, usize)>, Halt> {
        let Some((left, held)) = (Reach { length: self.length, from: self.from, at }).held(self.window) else {
            return Ok(None);
        };
        if self.whole || held.len() >= 2 {
            return Ok(character(held.get(..left).absent(Absent::PastEnd, held)));
        }
        self.fetch(at)?;
        let (Some(unit), None, true) = (self.window.first(), self.window.get(1), left > 1) else {
            return Ok(character(self.window.get(..left).absent(Absent::PastEnd, self.window)));
        };
        self.fetch(at.saturating_add(1))?;
        Ok(character(&[*unit, self.window.first().copied().absent_default(Absent::Empty)]))
    }

    /// 範囲の終わりの単位を一つだけの答えで読んでいれば、そこをもう一度尋ねる (下位の代用は除く。guest/dwlbr.golden の chunk)。
    ///
    /// # 契約
    /// - 拒む: 答えが足りなければ [`Halt::Text`]
    /// - 後: 持っている単位が終わりの一つだけなら、次の答え @test(sake::guests dwlbr::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 答えを取った後で止まる
    pub fn settle(&mut self) -> Result<(), Halt> {
        let last = self.length.saturating_sub(1);
        let alone = self.from == last && self.window.len() == 1;
        if !self.whole && alone && self.window.first().is_some_and(|unit| unit & 0xFC00 != 0xDC00) {
            self.fetch(last)?;
        }
        Ok(())
    }

    /// 位置 0 の文字 `first` の次の文字から、`keep` が前の文字と今の文字に真を答える間を辿り、止まった位置を返す。
    ///
    /// 文字の二つ目の単位の所でも読む (答えが足りなければ尋ねる)。
    ///
    /// # 契約
    /// - 拒む: 答えが足りなければ [`Halt::Text`]。`keep` が拒めばその理由
    /// - 後: `keep` が偽の文字の位置か、`until` を超えない範囲の終わり @test(a_source_is_asked_as_windows_asks) @test(sake::guests dwfallrun::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 答えを取った後で止まる
    #[flux_rs::spec(fn(&mut Self, First, usize, _) -> Result<usize, Halt>)]
    pub fn run(&mut self, first: First, until: usize, mut keep: impl FnMut(u32, u32) -> Result<bool, step::Halt>) -> Result<usize, Halt> {
        let until = until.min(self.length);
        let First { point: mut before, width: after } = first;
        let (mut at, mut inside) = (1, after.saturating_sub(1));
        while at < until {
            let Some((point, width)) = self.at(at)? else { break };
            if inside != 0 {
                inside = inside.saturating_sub(1);
            } else {
                if !keep(before, point)? {
                    return Ok(at);
                }
                before = point;
                inside = width.saturating_sub(1);
            }
            at = at.saturating_add(1);
        }
        Ok(until)
    }

    /// 位置 0 の文字 `first` の次の文字から、組として続く (`same` が前の文字と今の文字に真を答える) 間を辿り、止まった位置を返す。
    ///
    /// [`Walk::run`] と違って、`until` の位置の文字も読んでから止まり、範囲の終わりまで辿れば終わりの位置をもう一度尋ねる。片方だけの上位の
    /// 代用が終わりに在り、答えがその一つだけなら、そこでももう一度尋ねる (guest/dwfallrun.golden の chunk)。
    ///
    /// # 契約
    /// - 拒む: 答えが足りなければ [`Halt::Text`]
    /// - 後: `same` が偽の文字の位置か、`until` か範囲の終わりの近い方 @test(a_source_is_asked_as_windows_asks) @test(sake::guests dwfallrun::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 答えを取った後で止まる
    #[flux_rs::spec(fn(&mut Self, First, usize, _) -> Result<usize, Halt>)]
    pub fn reach(&mut self, first: First, until: usize, same: impl Fn(u32, u32) -> bool) -> Result<usize, Halt> {
        let First { point: mut before, width: after } = first;
        let (mut at, mut inside) = (1, after.saturating_sub(1));
        while at < self.length {
            let lone = self.from == at && self.window.len() == 1;
            let Some((point, width)) = self.at(at)? else { break };
            let last = at.saturating_add(1) >= self.length;
            if lone && last && point & 0xFFFF_FC00 == 0xD800 {
                self.fetch(at)?;
            }
            if at >= until {
                return Ok(until);
            }
            if inside != 0 {
                inside = inside.saturating_sub(1);
            } else {
                if !same(before, point) {
                    return Ok(at);
                }
                before = point;
                inside = width.saturating_sub(1);
            }
            at = at.saturating_add(1);
        }
        if !self.whole {
            self.fetch(self.length.saturating_sub(1))?;
        }
        Ok(until.min(self.length))
    }
}
