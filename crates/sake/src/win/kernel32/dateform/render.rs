//! 日付と時刻の書式を文字にする規則 (guest/datefmt.golden・guest/eradate.golden)。記憶やゲストには触れない。

use crate::win::kernel32::calendar::{Region, texts};
use crate::win::kernel32::clock::month_length;
use crate::win::kernel32::dostime::days_before;

/// 暦の表の種類: 元号の始まる年・元号・曜日 (月曜から)・曜日の短い名前・月・月の短い名前。
const ERA_YEARS: usize = 3;
const ERA_NAMES: usize = 4;
const DAYS: usize = 7;
const SHORT_DAYS: usize = 14;
const MONTHS: usize = 21;
const SHORT_MONTHS: usize = 34;
/// 暦の表の種類: 短い書式・長い書式・年と月の書式。
const SHORT_DATE: usize = 5;
const LONG_DATE: usize = 6;
const YEAR_MONTH: usize = 0x2F;
/// グレゴリオ暦・英語のグレゴリオ暦・和暦の番号。
const GREGORIAN: u32 = 1;
const GREGORIAN_US: u32 = 2;
const JAPANESE: u32 = 3;
/// 元号の始まる月と日 (暦の表の年の順、令和から)。
const ERA_STARTS: [(u64, u64); 5] = [(5, 1), (1, 8), (12, 25), (7, 30), (1, 1)];
/// 空白。
const SPACE: u16 = 0x20;
/// 引用符。
const QUOTE: u16 = 0x27;
/// 「年」と、元号の最初の年に使う「元」。
const YEAR: u16 = 0x5E74;
const FIRST: u16 = 0x5143;

/// 書式を作る言葉と、決まった書式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Language {
    /// 英語 (米国)。
    English,
    /// 日本語 (日本)。
    Japanese,
    /// 地域によらない (0x7F)。
    Invariant,
}

/// 旗だけで決まる日付の書式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DateStyle {
    /// 短い。
    Short,
    /// 長い。
    Long,
    /// 年と月。
    YearMonth,
}

impl Language {
    /// 名前の表の地域 (地域によらない言葉は英語と同じ名前)。
    ///
    /// # 契約
    /// - 後: 日本語は日本語、他は英語 @test(sake::guests datefmt::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> Region)]
    const fn region(self) -> Region {
        match self {
            Language::English | Language::Invariant => Region::English,
            Language::Japanese => Region::Japanese,
        }
    }

    /// 暦 `calendar` の種類 `kind` の最初の文字列。
    ///
    /// # 契約
    /// - 後: 表の最初の文字列。無ければ空 @test(sake::guests datefmt::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(Self, u32, usize) -> &str)]
    fn text(self, calendar: u32, kind: usize) -> &'static str {
        texts(self.region(), calendar, kind).first().copied().unwrap_or_default()
    }

    /// 書式を引く暦の番号。`alternate` は地域の別の暦を使うか。
    ///
    /// # 契約
    /// - 後: 別の暦は日本語なら和暦の 3、他は 2。使わなければ 1 @test(sake::guests eradate::the_default_host_matches_windows)
    #[flux_rs::sig(fn(Language, bool) -> u32{v: 1 <= v && v <= 3})]
    const fn calendar(self, alternate: bool) -> u32 {
        match (self, alternate) {
            (_, false) => GREGORIAN,
            (Language::Japanese, true) => JAPANESE,
            (Language::English | Language::Invariant, true) => GREGORIAN_US,
        }
    }

    /// 旗だけで決まる日付の書式 (`alternate` なら地域の別の暦の書式)。
    ///
    /// # 契約
    /// - 後: 地域によらない言葉は `MM/dd/yyyy`・`dddd, dd MMMM yyyy`・`yyyy MMMM`、他は暦の表の最初の書式 @test(sake::guests datefmt::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず、返すのは表の書式
    #[flux_rs::spec(fn(Self, DateStyle, bool) -> Vec<u16>)]
    pub(super) fn date_format(self, style: DateStyle, alternate: bool) -> Vec<u16> {
        let text = match (self, style) {
            (Language::Invariant, DateStyle::Short) => "MM/dd/yyyy",
            (Language::Invariant, DateStyle::Long) => "dddd, dd MMMM yyyy",
            (Language::Invariant, DateStyle::YearMonth) => "yyyy MMMM",
            (Language::English | Language::Japanese, DateStyle::Short) => self.text(self.calendar(alternate), SHORT_DATE),
            (Language::English | Language::Japanese, DateStyle::Long) => self.text(self.calendar(alternate), LONG_DATE),
            (Language::English | Language::Japanese, DateStyle::YearMonth) => self.text(self.calendar(alternate), YEAR_MONTH),
        };
        text.encode_utf16().collect()
    }

    /// 決まった時刻の書式。
    ///
    /// # 契約
    /// - 後: 英語は `h:mm:ss tt`、日本語は `H:mm:ss`、地域によらない言葉は `HH:mm:ss` @test(sake::guests datefmt::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず、返すのは定数の書式
    #[flux_rs::spec(fn(Self) -> Vec<u16>)]
    pub(super) fn time_format(self) -> Vec<u16> {
        let text = match self {
            Language::English => "h:mm:ss tt",
            Language::Japanese => "H:mm:ss",
            Language::Invariant => "HH:mm:ss",
        };
        text.encode_utf16().collect()
    }

    /// 午前か午後の印を、書式の `t` の数 `count` で書く文字。
    ///
    /// # 契約
    /// - 後: 1 個は印の最初の文字、2 個は印、3 個からは幅の狭い印 (英語の名前は小文字の最初の文字、日本語は印のまま) @test(sake::guests datefmt::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (分けるだけ)
    #[flux_rs::spec(fn(Self, bool, usize) -> &str)]
    const fn marker(self, afternoon: bool, count: usize) -> &'static str {
        match (self, afternoon, count) {
            (Language::Japanese, _, 1) => "午",
            (Language::Japanese, false, _) => "午前",
            (Language::Japanese, true, _) => "午後",
            (Language::English | Language::Invariant, false, 1) => "A",
            (Language::English | Language::Invariant, true, 1) => "P",
            (Language::English | Language::Invariant, false, 2) => "AM",
            (Language::English | Language::Invariant, true, 2) => "PM",
            (Language::English | Language::Invariant, false, _) => "a",
            (Language::English | Language::Invariant, true, _) => "p",
        }
    }
}

/// 書式の一つの部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Piece {
    /// 続く同じ書式の文字と、その数。
    Field(u16, usize),
    /// 書式の文字でない単位。
    Plain(u16),
    /// 引用符の中の単位。
    Quoted(u16),
    /// 引用符の始まり。
    Open,
}

/// 書式 `format` を、書式の文字 `letters` の続きと他の単位に分ける。
///
/// # 契約
/// - 後: 引用符の外の `letters` の同じ文字の続きは一つの `Field`、引用符の中 (閉じなければ終わりまで) の単位は `Open` の後の `Quoted` (二つ続く引用符は一つの引用符)、他は `Plain` @test(quotes_and_runs_split_the_format) @test(sake::guests datefmt::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (分けるだけ)
#[flux_rs::spec(fn(&[u16], &[u8]) -> Vec<Piece>)]
fn pieces(format: &[u16], letters: &[u8]) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::with_capacity(format.len());
    let mut quoted = false;
    let mut at = 0_usize;
    while let Some(&unit) = format.get(at) {
        let next = at.saturating_add(1);
        at = next;
        if unit == QUOTE {
            if quoted && format.get(next) == Some(&QUOTE) {
                out.push(Piece::Quoted(QUOTE));
                at = next.saturating_add(1);
            } else {
                if !quoted {
                    out.push(Piece::Open);
                }
                quoted = !quoted;
            }
        } else if quoted {
            out.push(Piece::Quoted(unit));
        } else if letters.iter().any(|letter| u16::from(*letter) == unit) {
            let count = format.get(next..).unwrap_or_default().iter().take_while(|other| **other == unit).count();
            out.push(Piece::Field(unit, count.saturating_add(1)));
            at = next.saturating_add(count);
        } else {
            out.push(Piece::Plain(unit));
        }
    }
    out
}

/// 部分 `index` のすぐ後が「年」か (一つの引用符の始まりは飛ばす)。
///
/// # 契約
/// - 後: すぐ後が引用符の外の「年」か、引用符の始まりとその中の「年」 (間に空の引用符・空白・書式の文字があれば違う) @test(sake::guests eradate::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (無ければ違う)
#[flux_rs::spec(fn(&[Piece], usize) -> bool)]
fn before_year(pieces: &[Piece], index: usize) -> bool {
    let rest = pieces.get(index.saturating_add(1)..).unwrap_or_default();
    rest.first() == Some(&Piece::Plain(YEAR)) || rest.starts_with(&[Piece::Open, Piece::Quoted(YEAR)])
}

/// 数 `value` を、少なくとも `width` 桁の 10 進で足す。
///
/// # 契約
/// - 後: `out` の後ろに 10 進の桁 (足りない桁は前に 0) @test(sake::guests datefmt::the_default_host_matches_windows)
/// - 変える: out
///
/// 篩型で絞らない: 数はどの値でも (桁にするだけ)
#[flux_rs::spec(fn(&mut Vec<u16>, u64, usize))]
fn number(out: &mut Vec<u16>, value: u64, width: usize) {
    out.extend(format!("{value:0width$}").encode_utf16());
}

/// 256 より小さい数 `value` の、並びの中の位置。
///
/// # 契約
/// - 後: 下位 8 ビットの値 @test(weekdays_and_eras_follow_the_calendar)
///
/// 篩型で絞らない: 値はどれでも (下位を取るだけ)
#[flux_rs::sig(fn(u64) -> usize)]
fn low(value: u64) -> usize {
    let [byte, ..] = value.to_le_bytes();
    usize::from(byte)
}

/// 文字にする日付 (範囲は確かめてある)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Date {
    /// 年。
    pub(super) year: u64,
    /// 月 (1 から)。
    pub(super) month: u64,
    /// 日 (1 から)。
    pub(super) day: u64,
}

impl Date {
    /// 曜日 (月曜が 0)。
    ///
    /// # 契約
    /// - 後: 1601 年 1 月 1 日 (月曜) からの日の数を 7 で割った余り @test(weekdays_and_eras_follow_the_calendar) @test(sake::guests datefmt::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 余りの範囲はバイトを介すので Flux は追えない
    #[flux_rs::spec(fn(Self) -> usize)]
    fn weekday(self) -> usize {
        low(days_before(self.year, self.month).saturating_add(self.day.saturating_sub(1)) % 7)
    }

    /// 元号の番号 (令和が 0) と、その元号の年。
    ///
    /// # 契約
    /// - 後: 始まりがこの日付より後でない最も新しい元号と、始まりの年を 1 年とした年。明治の始まりより前の日付は、明治と年の無い `None` @test(weekdays_and_eras_follow_the_calendar) @test(sake::guests eradate::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 欄は確かめた日付 (表と比べるだけ)
    #[flux_rs::spec(fn(Self) -> (usize, Option<u64>))]
    fn era(self) -> (usize, Option<u64>) {
        let years = texts(Region::Japanese, JAPANESE, ERA_YEARS);
        let mut oldest = 0_usize;
        for ((index, year), (month, day)) in years.iter().enumerate().zip(ERA_STARTS) {
            let first: u64 = year.parse().unwrap_or(u64::MAX);
            if (self.year, self.month, self.day) >= (first, month, day) {
                return (index, Some(self.year.saturating_sub(first).saturating_add(1)));
            }
            oldest = index;
        }
        (oldest, None)
    }

    /// 日付の一つの書式の文字を足す。
    ///
    /// # 契約
    /// - 後: `d`・`M` は 1 個で数、2 個で 2 桁、3 個で短い名前、4 個からは名前。`y` は 2 個まで年の下 2 桁、3 個からは年 (元号の年なら 2 桁から、西暦の年なら 4 桁から)。`g` は元号 @test(sake::guests datefmt::the_default_host_matches_windows) @test(sake::guests eradate::the_default_host_matches_windows)
    /// - 変える: out
    ///
    /// 篩型で絞らない: 文字と数はどの値でも (分けるだけ)
    #[flux_rs::spec(fn(Self, &mut Vec<u16>, Language, Option<(usize, Option<u64>)>, u16, usize))]
    fn field(self, out: &mut Vec<u16>, language: Language, era: Option<(usize, Option<u64>)>, letter: u16, count: usize) {
        let named = |kind: usize, index: usize| language.text(GREGORIAN, kind.saturating_add(index));
        match (letter, count) {
            (0x64, 1 | 2) => number(out, self.day, count),
            (0x64, 3) => out.extend(named(SHORT_DAYS, self.weekday()).encode_utf16()),
            (0x64, _) => out.extend(named(DAYS, self.weekday()).encode_utf16()),
            (0x4D, 1 | 2) => number(out, self.month, count),
            (0x4D, 3) => out.extend(named(SHORT_MONTHS, low(self.month.saturating_sub(1))).encode_utf16()),
            (0x4D, _) => out.extend(named(MONTHS, low(self.month.saturating_sub(1))).encode_utf16()),
            (0x79, _) => {
                let (year, digits) = if let Some((_, Some(year))) = era { (year, 2) } else { (self.year, 4) };
                if count <= 2 {
                    number(out, year % 100, count);
                } else {
                    number(out, year, digits);
                }
            }
            _ => {
                let mut name = language.text(GREGORIAN, ERA_NAMES);
                if let Some((index, _)) = era {
                    name = texts(Region::Japanese, JAPANESE, ERA_NAMES).get(index).copied().unwrap_or_default();
                }
                out.extend(name.encode_utf16());
            }
        }
    }

    /// 書式 `format` の文字。`mark` は読む向きの印。
    ///
    /// # 契約
    /// - 後: 書式の部分を順に [`Date::field`] とそのままの単位にした並び。印があれば各々の書式の文字と引用符の始まりの前に置く。元号の最初の年の `y` は (何個でも)、すぐ後が「年」 ([`before_year`]) なら「元」 @test(sake::guests datefmt::the_default_host_matches_windows) @test(sake::guests eradate::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
    #[flux_rs::spec(fn(Self, &[u16], Language, bool, Option<u16>) -> Vec<u16>)]
    pub(super) fn render(self, format: &[u16], language: Language, eras: bool, mark: Option<u16>) -> Vec<u16> {
        let era = eras.then(|| self.era());
        let first_year = matches!(era, Some((_, Some(1))));
        let mut out = Vec::new();
        let pieces = pieces(format, b"dMyg");
        for (index, piece) in pieces.iter().enumerate() {
            match *piece {
                Piece::Field(letter, count) => {
                    out.extend(mark);
                    if first_year && letter == 0x79 && before_year(&pieces, index) {
                        out.push(FIRST);
                    } else {
                        self.field(&mut out, language, era, letter, count);
                    }
                }
                Piece::Open => out.extend(mark),
                Piece::Plain(unit) | Piece::Quoted(unit) => out.push(unit),
            }
        }
        out
    }

    /// 欄が正しければ、その日付。
    ///
    /// # 契約
    /// - 拒む: 年が 1601..=30827 の外か、その月に無い日なら `None`
    /// - 後: その欄の日付 @kani(only_calendar_days_are_dates)
    ///
    /// 篩型で絞らない: 欄はゲストの値で、u16 の全ての値をとる (誤りは None)
    #[flux_rs::sig(fn(u64, u64, u64) -> Option<Date>)]
    pub(super) fn checked(year: u64, month: u64, day: u64) -> Option<Date> {
        ((1601..=30827).contains(&year) && day != 0 && day <= month_length(year, month)).then_some(Date { year, month, day })
    }
}

/// 省く時刻の部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Omit {
    /// 分と秒。
    pub(super) minutes: bool,
    /// 秒。
    pub(super) seconds: bool,
    /// 午前か午後の印。
    pub(super) marker: bool,
}

/// 省いた時刻の部分の後の、書式の読み方。
///
/// Windows は省いた分か秒のすぐ後が引用符の中の単位なら、そこから先を二つずつ読み飛ばす (二つ目は書式の文字でも消える)。
/// 引用符の中の単位が一つと奇数個の並びで後の書式の文字が欠けるのはこのため (guest/eradate.golden の between)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Skip {
    /// 省いていない (直前の部分は書いた)。
    Nothing,
    /// 分か秒を省いたすぐ後。
    Fresh,
    /// 分か秒を省いた後を、一つずつ読み飛ばす。
    Single,
    /// 分か秒を省いた後を二つずつ読み飛ばす、その一つ目。
    First,
    /// 分か秒を省いた後を二つずつ読み飛ばす、その二つ目 (何でも消える)。
    Second,
    /// 午前か午後の印を省いた後。
    Marker,
}

impl Skip {
    /// 次の部分 `piece` を読む。
    ///
    /// # 契約
    /// - 後: 読んだ後の読み方と、消えずに残る部分。二つ目なら単位を一つだけ消す @test(skipping_eats_pairs_after_a_quote) @test(sake::guests eradate::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 部分はどれでも (分けるだけ)
    #[flux_rs::spec(fn(Self, Piece) -> (Skip, Option<Piece>))]
    const fn read(self, piece: Piece) -> (Skip, Option<Piece>) {
        match (self, piece) {
            (Skip::Nothing, _) => (Skip::Nothing, Some(piece)),
            // 続く二つの引用符は、省いた後では閉じて開くだけ。
            (_, Piece::Open | Piece::Quoted(QUOTE)) => (self, None),
            (Skip::Fresh | Skip::Second, Piece::Quoted(_)) | (Skip::Second, Piece::Plain(_) | Piece::Field(_, 0 | 1)) => (Skip::First, None),
            (Skip::Second, Piece::Field(letter, count)) => (Skip::First, Some(Piece::Field(letter, count.saturating_sub(1)))),
            (Skip::First, Piece::Plain(_) | Piece::Quoted(_)) => (Skip::Second, Some(piece)),
            (Skip::First, Piece::Field(..)) => (Skip::First, Some(piece)),
            (Skip::Fresh | Skip::Single, _) => (Skip::Single, Some(piece)),
            (Skip::Marker, _) => (Skip::Marker, Some(piece)),
        }
    }

    /// 省く分か秒の `count` 個の続きを読んだ後の読み方。
    ///
    /// # 契約
    /// - 後: 省き始めならすぐ後、二つずつなら個数だけ進めた側、一つずつならそのまま @test(skipping_eats_pairs_after_a_quote) @test(sake::guests eradate::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 個数はどの値でも (偶奇を見るだけ)
    #[flux_rs::spec(fn(Self, usize) -> Skip)]
    const fn past_clock(self, count: usize) -> Skip {
        match self {
            Skip::Nothing | Skip::Marker | Skip::Fresh => Skip::Fresh,
            Skip::Single => Skip::Single,
            Skip::First if count.is_multiple_of(2) => Skip::First,
            Skip::First => Skip::Second,
            Skip::Second if count.is_multiple_of(2) => Skip::Second,
            Skip::Second => Skip::First,
        }
    }
}

/// 文字にする時刻 (範囲は確かめてある)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Time {
    /// 時。
    pub(super) hour: u64,
    /// 分。
    pub(super) minute: u64,
    /// 秒 (うるう秒の 60 もある)。
    pub(super) second: u64,
}

impl Time {
    /// 欄が正しければ、その時刻。
    ///
    /// # 契約
    /// - 拒む: 時が 24 から、分が 60 から、秒が 61 から、ミリ秒が 1000 からなら `None`
    /// - 後: その欄の時刻 @kani(leap_seconds_are_times)
    ///
    /// 篩型で絞らない: 欄はゲストの値で、u16 の全ての値をとる (誤りは None)
    #[flux_rs::sig(fn(u64, u64, u64, u64) -> Option<Time>)]
    pub(super) fn checked(hour: u64, minute: u64, second: u64, milliseconds: u64) -> Option<Time> {
        (hour < 24 && minute < 60 && second <= 60 && milliseconds < 1000).then_some(Time { hour, minute, second })
    }

    /// 時刻の一つの書式の文字を足す。
    ///
    /// # 契約
    /// - 後: `h` は 12 時間 (0 時は 12)、`H` と `twenty_four` の `h` は 24 時間、`m`・`s` は分・秒で、1 個は数、2 個からは 2 桁。`t` は [`Language::marker`] @test(sake::guests datefmt::the_default_host_matches_windows)
    /// - 変える: out
    ///
    /// 篩型で絞らない: 文字と数はどの値でも (分けるだけ)
    #[flux_rs::spec(fn(Self, &mut Vec<u16>, Language, bool, u16, usize))]
    fn field(self, out: &mut Vec<u16>, language: Language, twenty_four: bool, letter: u16, count: usize) {
        let width = count.min(2);
        match letter {
            0x68 if !twenty_four => number(out, if self.hour.is_multiple_of(12) { 12 } else { self.hour % 12 }, width),
            0x68 | 0x48 => number(out, self.hour, width),
            0x6D => number(out, self.minute, width),
            0x73 => number(out, self.second, width),
            _ => out.extend(language.marker(self.hour >= 12, count).encode_utf16()),
        }
    }

    /// 書式 `format` の文字。
    ///
    /// # 契約
    /// - 後: 書式の部分を順に [`Time::field`] とそのままの単位にした並び。分か秒を省くと、直前の部分からそこまでの引用符の外の単位と引用符そのものを除き、次に書く部分までは [`Skip`] の読み方で引用符の外の空白だけを残す。印を省くと、直前の部分から次に書く部分までを除く。もう書く部分が無ければ省いた後の空白も除く @test(sake::guests datefmt::the_default_host_matches_windows) @test(sake::guests eradate::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
    #[flux_rs::spec(fn(Self, &[u16], Language, bool, Omit) -> Vec<u16>)]
    pub(super) fn render(self, format: &[u16], language: Language, twenty_four: bool, omit: Omit) -> Vec<u16> {
        let mut out = Vec::new();
        // 直前に書いた部分の後の単位と、その引用符の中か。
        let mut between: Vec<(u16, bool)> = Vec::new();
        let mut skip = Skip::Nothing;
        for piece in pieces(format, b"hHmst") {
            let (after, left) = skip.read(piece);
            skip = after;
            match left {
                Some(Piece::Field(letter, count)) => {
                    let clock = (letter == 0x6D && omit.minutes) || (letter == 0x73 && (omit.minutes || omit.seconds));
                    if clock {
                        if skip == Skip::Nothing {
                            for (unit, quoted) in &between {
                                if *quoted && *unit != QUOTE {
                                    out.push(*unit);
                                }
                            }
                            between.clear();
                        }
                        skip = skip.past_clock(count);
                    } else if letter == 0x74 && omit.marker {
                        between.clear();
                        skip = Skip::Marker;
                    } else {
                        out.extend(between.iter().map(|(unit, _)| *unit));
                        between.clear();
                        self.field(&mut out, language, twenty_four, letter, count);
                        skip = Skip::Nothing;
                    }
                }
                Some(Piece::Plain(unit)) if skip == Skip::Nothing || (unit == SPACE && skip != Skip::Marker) => between.push((unit, false)),
                Some(Piece::Quoted(unit)) if skip == Skip::Nothing => between.push((unit, true)),
                Some(Piece::Plain(_) | Piece::Quoted(_) | Piece::Open) | None => {}
            }
        }
        if skip == Skip::Nothing {
            out.extend(between.iter().map(|(unit, _)| *unit));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::{Date, Language, Omit, Piece, Time, pieces};

    #[test]
    fn weekdays_and_eras_follow_the_calendar() {
        let date = |year, month, day| Date { year, month, day };
        for (day, weekday, era) in [
            (date(2026, 1, 5), 0, (0, Some(8))),
            (date(2019, 5, 1), 2, (0, Some(1))),
            (date(2019, 4, 30), 1, (1, Some(31))),
            (date(1989, 1, 7), 5, (2, Some(64))),
            (date(1926, 12, 24), 4, (3, Some(15))),
            (date(1912, 7, 29), 0, (4, Some(45))),
            (date(1867, 12, 31), 1, (4, None)),
        ] {
            assert_eq!((day.weekday(), day.era()), (weekday, era), "{day:?}");
        }
    }

    #[test]
    fn skipping_eats_pairs_after_a_quote() {
        let time = Time { hour: 13, minute: 45, second: 59 };
        let without_seconds = Omit { minutes: false, seconds: true, marker: false };
        for (format, expected) in [
            ("hmmss'C'tt'G'", "145PMG"),
            ("hmmss'CC'tt'G'", "145PG"),
            ("hmmss'CC't'G'", "145"),
            ("hmmss'C' tt'G'", "145 PG"),
            ("hmmss 'C'tt'G'", "145 PMG"),
            ("hmm'C''D'ss'C''D'tt'G'", "145CDPG"),
        ] {
            let format: Vec<u16> = format.encode_utf16().collect();
            assert_eq!(time.render(&format, Language::English, false, without_seconds), expected.encode_utf16().collect::<Vec<u16>>());
        }
    }

    #[test]
    fn quotes_and_runs_split_the_format() {
        let split = |text: &str| pieces(&text.encode_utf16().collect::<Vec<u16>>(), b"dM");
        assert_eq!(split("ddM"), [Piece::Field(0x64, 2), Piece::Field(0x4D, 1)]);
        assert_eq!(split("'d''M' d"), [Piece::Open, Piece::Quoted(0x64), Piece::Quoted(0x27), Piece::Quoted(0x4D), Piece::Plain(0x20), Piece::Field(0x64, 1)]);
        assert_eq!(split("''d''"), [Piece::Open, Piece::Field(0x64, 1), Piece::Open]);
        assert_eq!(split("'d"), [Piece::Open, Piece::Quoted(0x64)]);
        assert_eq!(split(""), []);
    }
}
