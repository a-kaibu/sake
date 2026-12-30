//! 分けた日時の文字列を、日と時刻に組み立てる。
//!
//! 全て Windows 実機 (guest/varday.golden・guest/varjapan.golden) で測った。
//! - 日は二つか三つの部分で、時刻の前か後にまとまる。時刻は区切りの在る二つか三つの数か、午前か午後の印の付いた一つの数。間は空白だけ。
//! - 三つの数は、英語なら月日年・年月日・日月年、日本語なら年月日・月日年・日月年の順に、暦に在る始めのもの。二つの数は、今年の月日・日月、年と月の順。
//!   名前の月と二つの数は、英語なら日と年、日本語なら年と日が先で、暦に無ければ逆。
//! - 0 から 49 の年は 2000 年代、50 から 99 は 1900 年代。元号の年は足すだけ。
//! - 時刻より前の印は、間に付く字の無い二つの部分の日が在れば忘れられる。英語の印は始めか時刻のすぐ後だけで、後のものが勝つ。日本語の印はどこにも置けるが一つだけ。
//! - 年月日時分秒の付いた数は、付かない数と混ぜられない。時分秒は日の後だけで、付かない日なら三つの部分が要る。

use sake_num::{Absent, OrAbsent as _};

use crate::Refused;
use super::super::locale::Locale;
use super::text::{Half, Item, Part};
use super::day;
mod parts;
use parts::seconds;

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
pub struct Moment {
    /// 1899 年 12 月 30 日からの日の数。日が無ければ 0。
    pub days: i64,
    /// 0 時からの秒。
    pub seconds: u32,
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
pub(crate) fn moment(items: &[Item], locale: Locale, today: u32) -> Result<Moment, Refused> {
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
fn clock_run(first: u32, mut rest: &[Item]) -> (Vec<u32>, &[Item]) {
    let mut run = vec![first];
    while let (Some(Item::Colon), Some(Item::Number(number))) = (rest.first(), rest.get(1)) {
        run.push(*number);
        rest = rest.get(2..).absent_default(Absent::PastEnd);
    }
    (run, rest)
}

/// 空の欄に数を置く。
///
/// # 契約
/// - 拒む: 欄が空でなければ DISP_E_TYPEMISMATCH
/// - 後: 欄は `number` @test(sake::guests varjapan::the_default_host_matches_windows)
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
    /// - 失敗: 変えうる self — 元号を消した後で止まる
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
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Refused>)]
    const fn era(&mut self, base: u32) -> Result<(), Refused> {
        if self.half.is_some() || !self.pieces.is_empty() || self.era.is_some() {
            return Err(Refused::Mismatch);
        }
        self.era = Some(base);
        Ok(())
    }

    /// 日と時刻を決める。
    ///
    /// # 契約
    /// - 拒む: 日も時刻も無いか、暦と時計に無ければ `None`
    /// - 後: 規則はこのファイルの先頭 @test(sake::guests varjapan::the_default_host_matches_windows)
    fn finish(&self, today: u32) -> Option<Moment> {
        let tagged = self.clock.iter().any(Option::is_some);
        if self.era.is_some() || (tagged && !matches!(self.pieces.len(), 0 | 3)) {
            return None;
        }
        let clock = if tagged { Some(self.clock.map(|part| part.absent(Absent::Omitted, 0))) } else { self.time };
        let seconds = match clock {
            Some(clock) => Some(seconds(clock, self.half)?),
            None => None,
        };
        let days = if self.pieces.is_empty() && self.parts.iter().all(Option::is_none) { None } else { Some(self.days(today)?) };
        if days.is_none() && seconds.is_none() {
            return None;
        }
        Some(Moment { days: days.absent(Absent::Omitted, 0), seconds: seconds.absent(Absent::Omitted, 0) })
    }
}

