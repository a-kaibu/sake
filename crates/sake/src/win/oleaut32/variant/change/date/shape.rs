//! 分けた日時の文字列を、日と時刻に組み立てる。
//!
//! 全て Windows 実機 (guest/varday.golden・guest/varjapan.golden) で測った。
//! - 日は二つか三つの部分で、時刻の前か後にまとまる。時刻は区切りの在る二つか三つの数か、午前か午後の印の付いた一つの数。間は空白だけ。
//! - 三つの数は、英語なら月日年・年月日・日月年、日本語なら年月日・月日年・日月年の順に、暦に在る始めのもの。二つの数は、今年の月日・日月、年と月の順。
//!   名前の月と二つの数は、英語なら日と年、日本語なら年と日が先で、暦に無ければ逆。
//! - 0 から 49 の年は 2000 年代、50 から 99 は 1900 年代。元号の年は足すだけ。
//! - 時刻より前の印は、間に付く字の無い二つの部分の日が在れば忘れられる。英語の印は始めか時刻のすぐ後だけで、後のものが勝つ。日本語の印はどこにも置けるが一つだけ。
//! - 年月日時分秒の付いた数は、付かない数と混ぜられない。時分秒は日の後だけで、付かない日なら三つの部分が要る。

use super::super::Refused;
use super::super::locale::Locale;
use super::text::{Half, Item, Part};
use super::day;

#[cfg(kani)]
mod proofs;

/// 時刻の部分の数の最大。
const CLOCK: usize = 3;

/// 日の一つの部分の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// 数。
    Number,
    /// 名前で書いた月。
    Month,
    /// 元号で決まった年。
    Year,
}

/// 日の一つの部分。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Piece {
    /// 種類。
    kind: Kind,
    /// 値。
    value: u32,
}

/// 組み立てた日と時刻。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Moment {
    /// 1899 年 12 月 30 日からの日の数。日が無ければ 0。
    pub(super) days: i64,
    /// 0 時からの秒。
    pub(super) seconds: u32,
}

/// 組み立てる途中。
#[derive(Debug, Clone)]
struct Shape {
    locale: Locale,
    /// 付く字の無い日の部分。
    pieces: Vec<Piece>,
    /// 年・月・日の付いた数。
    parts: [Option<u32>; 3],
    /// 時・分・秒の付いた数。
    clock: [Option<u32>; 3],
    /// 区切りか印で書いた時刻。
    time: Option<[u32; 3]>,
    /// 午前か午後。
    half: Option<Half>,
    /// 日の部分の間に印が在ったか。
    half_inside: bool,
    /// 年の数を待つ元号。
    era: Option<u32>,
    /// 日の部分をこれ以上足せないか。
    closed: bool,
}

/// 一つ前に在ったもの。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Before {
    /// 始め。
    Start,
    /// 付く字の無い日の部分か元号。
    Piece,
    /// 日の区切り。
    Slash,
    /// 区切りか印で書いた時刻。
    Time,
    /// 他。
    Other,
}

/// `items` を日と時刻に組み立てる。`today` は今年。
///
/// # 契約
/// - 拒む: 日時の書き方でないか、暦と時計に無ければ DISP_E_TYPEMISMATCH
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varday::the_default_host_matches_windows) @test(sake::guests varjapan::the_default_host_matches_windows)
///
/// 篩型で絞らない: 年は暦の計算が範囲を確かめる
#[flux_rs::spec(fn(&[Item], Locale, u32) -> Result<Moment, Refused>)]
pub(super) fn moment(items: &[Item], locale: Locale, today: u32) -> Result<Moment, Refused> {
    let mut shape = Shape { locale, pieces: Vec::new(), parts: [None; 3], clock: [None; 3], time: None, half: None, half_inside: false, era: None, closed: false };
    let mut before = Before::Start;
    let mut rest = items;
    while let Some((&item, tail)) = rest.split_first() {
        rest = tail;
        before = match item {
            Item::Number(number) => {
                let (run, after) = clock_run(number, tail);
                let marked = matches!(tail.first(), Some(Item::Half(_))) && (locale == Locale::English || tail.len() == 1);
                if run.len() > 1 || marked {
                    if before == Before::Slash || matches!(after.first(), Some(Item::Slash | Item::Colon)) {
                        return Err(Refused::Mismatch);
                    }
                    shape.time(&run)?;
                    rest = after;
                    Before::Time
                } else {
                    shape.piece(Piece { kind: Kind::Number, value: number })?;
                    Before::Piece
                }
            }
            Item::Month(month) => {
                shape.piece(Piece { kind: Kind::Month, value: month })?;
                Before::Piece
            }
            Item::Era(base) => {
                shape.era(base)?;
                Before::Piece
            }
            Item::Slash if before == Before::Piece && matches!(tail.first(), Some(Item::Number(_) | Item::Month(_))) => Before::Slash,
            Item::Slash | Item::Colon => return Err(Refused::Mismatch),
            Item::Part(part, number) => {
                shape.part(part, number)?;
                Before::Other
            }
            Item::Half(half) => {
                shape.half(half, before)?;
                Before::Other
            }
        };
    }
    shape.finish(today).ok_or(Refused::Mismatch)
}

/// 数 `first` から、時刻の区切りで続く数の列と、その後の残り。
///
/// # 契約
/// - 後: 列は一つ以上の数で、残りは列の後から @test(sake::guests varday::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数は並べるだけ
#[flux_rs::spec(fn(u32, &[Item]) -> (Vec<u32>, &[Item]))]
fn clock_run(first: u32, mut rest: &[Item]) -> (Vec<u32>, &[Item]) {
    let mut run = vec![first];
    while let (Some(Item::Colon), Some(Item::Number(number))) = (rest.first(), rest.get(1)) {
        run.push(*number);
        rest = rest.get(2..).unwrap_or_default();
    }
    (run, rest)
}

/// 空の欄に数を置く。
///
/// # 契約
/// - 拒む: 欄が空でなければ DISP_E_TYPEMISMATCH
/// - 後: 欄は `number` @test(sake::guests varjapan::the_default_host_matches_windows)
/// - 変える: place
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 数は置くだけ
#[flux_rs::spec(fn(&mut Option<u32>, u32) -> Result<(), Refused>)]
const fn put(place: &mut Option<u32>, number: u32) -> Result<(), Refused> {
    if place.is_some() {
        return Err(Refused::Mismatch);
    }
    *place = Some(number);
    Ok(())
}

impl Shape {
    /// 付く字の無い日の部分を足す。
    ///
    /// # 契約
    /// - 拒む: 付く字の在る日と混ざるか、時刻で切れた日の後か、始めの英語の印の後の月の名前か、間に印の在る月の名前か、0 年の元号なら DISP_E_TYPEMISMATCH
    /// - 後: 元号を待っていれば、その年になる @test(sake::guests varjapan::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 元号を消した後で止まる
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&mut Self, Piece) -> Result<(), Refused>)]
    fn piece(&mut self, piece: Piece) -> Result<(), Refused> {
        let named = piece.kind == Kind::Month;
        let led = self.locale == Locale::English && self.half.is_some() && self.pieces.is_empty() && self.time.is_none();
        if self.closed || self.parts.iter().any(Option::is_some) || (named && (led || self.half_inside)) {
            return Err(Refused::Mismatch);
        }
        let piece = match self.era.take() {
            None => piece,
            Some(base) => {
                if piece.kind != Kind::Number || piece.value == 0 {
                    return Err(Refused::Mismatch);
                }
                Piece { kind: Kind::Year, value: base.saturating_add(piece.value) }
            }
        };
        self.pieces.push(piece);
        Ok(())
    }

    /// 元号を足す。
    ///
    /// # 契約
    /// - 拒む: 印か、付く字の無い日の部分か、別の元号の後なら DISP_E_TYPEMISMATCH
    /// - 後: 次の数を年にする @test(sake::guests varjapan::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 年は覚えるだけ
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Refused>)]
    const fn era(&mut self, base: u32) -> Result<(), Refused> {
        if self.half.is_some() || !self.pieces.is_empty() || self.era.is_some() {
            return Err(Refused::Mismatch);
        }
        self.era = Some(base);
        Ok(())
    }

    /// 付く字の在る数を足す。
    ///
    /// # 契約
    /// - 拒む: 同じ字が二度か、付かない日と混ざるか、時刻の後の日か、元号の後の年でない数なら DISP_E_TYPEMISMATCH
    /// - 後: 時分秒を足せば日は閉じる @test(sake::guests varjapan::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 元号を消した後で止まる
    ///
    /// 篩型で絞らない: 数は覚えるだけ
    #[flux_rs::spec(fn(&mut Self, Part, u32) -> Result<(), Refused>)]
    fn part(&mut self, part: Part, number: u32) -> Result<(), Refused> {
        let era = self.era.take();
        if era.is_some() && (part != Part::Year || number == 0) {
            return Err(Refused::Mismatch);
        }
        let [year, month, day] = &mut self.parts;
        let [hour, minute, second] = &mut self.clock;
        let (place, date) = match part {
            Part::Year => (year, true),
            Part::Month => (month, true),
            Part::Day => (day, true),
            Part::Hour => (hour, false),
            Part::Minute => (minute, false),
            Part::Second => (second, false),
        };
        if if date { self.closed || !self.pieces.is_empty() } else { self.time.is_some() } {
            return Err(Refused::Mismatch);
        }
        put(place, match (part, era) {
            (Part::Year, Some(base)) => base.saturating_add(number),
            (Part::Year, None) => century(number & 0xFFFF),
            _ => number & 0xFFFF,
        })?;
        self.closed = self.closed || !date;
        Ok(())
    }

    /// 印を足す。`before` は一つ前のもの。
    ///
    /// # 契約
    /// - 拒む: 置けない所の印と、日本語の二つ目の印は DISP_E_TYPEMISMATCH
    /// - 後: 規則はこのファイルの先頭 @test(sake::guests varday::the_default_host_matches_windows) @test(sake::guests varjapan::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&mut Self, Half, Before) -> Result<(), Refused>)]
    const fn half(&mut self, half: Half, before: Before) -> Result<(), Refused> {
        let placed = match self.locale {
            Locale::English => matches!(before, Before::Start | Before::Time),
            Locale::Japanese => self.half.is_none() && self.era.is_none(),
        };
        if !placed {
            return Err(Refused::Mismatch);
        }
        self.half = Some(half);
        self.half_inside = !self.pieces.is_empty();
        Ok(())
    }

    /// 区切りか印で書いた時刻を足す。
    ///
    /// # 契約
    /// - 拒む: 二つ目の時刻か、四つ以上の数か、元号の後なら DISP_E_TYPEMISMATCH
    /// - 後: 前に二つの部分の日が在れば、区切りの在る時刻は前の印を忘れさせる @test(sake::guests varday::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 数は 16 ビットで切る
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Result<(), Refused>)]
    fn time(&mut self, run: &[u32]) -> Result<(), Refused> {
        if self.time.is_some() || self.clock.iter().any(Option::is_some) || self.era.is_some() || run.len() > CLOCK {
            return Err(Refused::Mismatch);
        }
        let at = |index: usize| run.get(index).copied().unwrap_or(0) & 0xFFFF;
        self.time = Some([at(0), at(1), at(2)]);
        if self.pieces.len() == 2 && run.len() > 1 {
            self.half = None;
        }
        self.closed = !self.pieces.is_empty() || self.parts.iter().any(Option::is_some);
        Ok(())
    }

    /// 日と時刻を決める。
    ///
    /// # 契約
    /// - 拒む: 日も時刻も無いか、暦と時計に無ければ `None`
    /// - 後: 規則はこのファイルの先頭 @test(sake::guests varjapan::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 年は暦の計算が範囲を確かめる
    #[flux_rs::spec(fn(&Self, u32) -> Option<Moment>)]
    fn finish(&self, today: u32) -> Option<Moment> {
        let tagged = self.clock.iter().any(Option::is_some);
        if self.era.is_some() || (tagged && !matches!(self.pieces.len(), 0 | 3)) {
            return None;
        }
        let clock = if tagged { Some(self.clock.map(|part| part.unwrap_or(0))) } else { self.time };
        let seconds = match clock {
            Some(clock) => Some(seconds(clock, self.half)?),
            None => None,
        };
        let days = if self.pieces.is_empty() && self.parts.iter().all(Option::is_none) { None } else { Some(self.days(today)?) };
        if days.is_none() && seconds.is_none() {
            return None;
        }
        Some(Moment { days: days.unwrap_or(0), seconds: seconds.unwrap_or(0) })
    }

    /// 日の部分から決まる日。
    ///
    /// # 契約
    /// - 拒む: 部分の数が合わないか、どの順でも暦に無ければ `None`
    /// - 後: 規則はこのファイルの先頭 @test(sake::guests varday::the_default_host_matches_windows) @test(sake::guests varjapan::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 年は暦の計算が範囲を確かめる
    #[flux_rs::spec(fn(&Self, u32) -> Option<i64>)]
    fn days(&self, today: u32) -> Option<i64> {
        if self.pieces.len() > 3 {
            return None;
        }
        let kind = |at: usize| self.pieces.get(at).map(|piece| piece.kind);
        let value = |at: usize| self.pieces.get(at).map_or(0, |piece| piece.value);
        let (a, b, c) = (value(0), value(1), value(2));
        // 月の名前のある三つの、月と、残りの二つ (書いた順)。英語は日を先に、日本語は年を先に試す。
        let named = |month: u32, first: u32, second: u32| {
            let (day_first, year_first) = ((century(second), month, first), (century(first), month, second));
            if self.locale == Locale::English { vec![day_first, year_first] } else { vec![year_first, day_first] }
        };
        // (年, 月, 日) の候補を、試す順に並べる。
        let tries: Vec<(u32, u32, u32)> = match (kind(0), kind(1), kind(2)) {
            (None, _, _) => {
                let [year, month, day] = self.parts;
                match (year, month, day) {
                    (Some(year), Some(month), day) => vec![(year, month, day.unwrap_or(1))],
                    (None, Some(month), Some(day)) => vec![(today, month, day)],
                    _ => return None,
                }
            }
            (Some(Kind::Year), Some(Kind::Number | Kind::Month), None) => vec![(a, b, 1)],
            (Some(Kind::Year), Some(Kind::Number | Kind::Month), Some(Kind::Number)) => vec![(a, b, c)],
            (Some(Kind::Year), Some(Kind::Number), Some(Kind::Month)) => vec![(a, c, b)],
            (Some(Kind::Month), Some(Kind::Number), None) => vec![(today, a, b), (century(b), a, 1)],
            (Some(Kind::Number), Some(Kind::Month), None) => vec![(today, b, a), (century(a), b, 1)],
            (Some(Kind::Number), Some(Kind::Number), None) => vec![(today, a, b), (today, b, a), (century(b), a, 1), (century(a), b, 1)],
            (Some(Kind::Month), Some(Kind::Number), Some(Kind::Number)) => named(a, b, c),
            (Some(Kind::Number), Some(Kind::Month), Some(Kind::Number)) => named(b, a, c),
            (Some(Kind::Number), Some(Kind::Number), Some(Kind::Month)) => named(c, a, b),
            (Some(Kind::Number), Some(Kind::Number), Some(Kind::Number)) => {
                let (month_first, year_first, day_first) = ((century(c), a, b), (century(a), b, c), (century(c), b, a));
                if self.locale == Locale::English { vec![month_first, year_first, day_first] } else { vec![year_first, month_first, day_first] }
            }
            _ => return None,
        };
        tries.iter().find_map(|&(year, month, date)| day(u64::from(year), u64::from(month), u64::from(date)))
    }
}

/// 二桁の年の世紀を補う。
///
/// # 契約
/// - 後: 0 から 49 は 2000 年代、50 から 99 は 1900 年代、100 からはそのまま @kani(oleaut_date_century)
///
/// 篩型で絞らない: 年は飽和の足し算をするだけ
#[flux_rs::spec(fn(u32) -> u32)]
const fn century(year: u32) -> u32 {
    match year {
        0..=49 => year.saturating_add(2000),
        50..=99 => year.saturating_add(1900),
        _ => year,
    }
}

/// 時・分・秒の、0 時からの秒。
///
/// # 契約
/// - 拒む: 時計に無ければ `None`
/// - 後: 午前の 12 時は 0 時、午後の 12 時より前は 12 を足す。13 時からは印を見ない @kani(oleaut_date_seconds)
///
/// 篩型で絞らない: 範囲を確かめてから掛ける
#[flux_rs::spec(fn([u32; 3], Option<Half>) -> Option<u32>)]
const fn seconds([hour, minute, second]: [u32; 3], half: Option<Half>) -> Option<u32> {
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let hour = match (half, hour) {
        (Some(Half::Morning), 12) => 0,
        (Some(Half::Afternoon), 0..12) => hour.saturating_add(12),
        _ => hour,
    };
    Some(hour.saturating_mul(3600).saturating_add(minute.saturating_mul(60)).saturating_add(second))
}
