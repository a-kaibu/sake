//! 日時の文字列を、数・月の名前・印・区切りに分ける。
//!
//! 全て Windows 実機 (guest/varday.golden・guest/varjapan.golden) で測った。
//! - 英語の月の名前は、どちらのロケールでも、始めの三文字から後ろを省ける。すぐ後に点を一つ付けられ、数字とは離して書く。
//! - 午前と午後の印は am・pm・a・p (大文字と小文字は同じ)。始めに置いた英語の印と、日本語での一文字の印は、後の数字と離して書く。
//! - 日本語では、数の後の年月日時分秒と、午前・午後、元号 (名前・始めの一文字・英字) も読む。

use crate::win::cases::Oleaut32Case;

use super::super::Refused;
use super::super::locale::{Cursor, Locale};

/// 月の名前。
const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
/// 省いた月の名前の最も短い長さ。
const MONTH_LETTERS: usize = 3;
/// 元号の英字・一文字・名前と、元年の前の年。
const ERAS: [(&str, &str, &str, u32); 5] = [("m", "明", "治", 1867), ("t", "大", "正", 1911), ("s", "昭", "和", 1925), ("h", "平", "成", 1988), ("r", "令", "和", 2018)];

/// 数の後に付く字。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    /// 年。
    Year,
    /// 月。
    Month,
    /// 日。
    Day,
    /// 時。
    Hour,
    /// 分。
    Minute,
    /// 秒。
    Second,
}

/// 字と、それが付けるもの。
const PARTS: [(&str, Part); 6] = [("年", Part::Year), ("月", Part::Month), ("日", Part::Day), ("時", Part::Hour), ("分", Part::Minute), ("秒", Part::Second)];

/// 午前か午後。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Half {
    /// 午前。
    Morning,
    /// 午後。
    Afternoon,
}

/// 文字列の一つの部分。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Item {
    /// 数。
    Number(u32),
    /// 年月日時分秒の付いた数。
    Part(Part, u32),
    /// 名前で書いた月 (1 から)。
    Month(u32),
    /// 午前か午後の印。
    Half(Half),
    /// 元号。値は元年の前の年。
    Era(u32),
    /// 日の区切り (`/`・`-`・`,`)。
    Slash,
    /// 時刻の区切り (`:`・`.`)。
    Colon,
}

/// 省いてもよい月の名前 `word` (小文字) の月。
///
/// # 契約
/// - 拒む: どの月でもなければ `None`
/// - 後: 1 から 12 @test(sake::guests varday::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&str) -> Option<u32>)]
fn month(word: &str) -> Option<u32> {
    if word.len() < MONTH_LETTERS {
        return None;
    }
    MONTHS.iter().zip(1u32..).find(|(name, _)| name.starts_with(word)).map(|(_, month)| month)
}

/// 分ける途中。
struct Scanner<'a> {
    cursor: Cursor<'a>,
    items: Vec<Item>,
    /// 次の数字を、すぐ後に続けて書けないか。
    apart: bool,
}

/// 日時の文字列 `units` を分ける。
///
/// # 契約
/// - 拒む: 読めない文字か綴りが在れば DISP_E_TYPEMISMATCH。英語で始めの印に続く名前は `Case`
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varday::the_default_host_matches_windows) @test(sake::guests varjapan::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&[u16], Locale) -> Result<Vec<Item>, Refused>)]
pub(super) fn items(units: &[u16], locale: Locale) -> Result<Vec<Item>, Refused> {
    let mut scanner = Scanner { cursor: Cursor::new(units, locale), items: Vec::new(), apart: false };
    loop {
        let spaced = scanner.cursor.blanks();
        let Some(unit) = scanner.cursor.ascii() else { return Ok(scanner.items) };
        let glued = !spaced && scanner.apart;
        let after_number = !spaced && matches!(scanner.items.last(), Some(Item::Number(_)));
        scanner.apart = false;
        match unit {
            b'0'..=b'9' if glued => return Err(Refused::Mismatch),
            b'0'..=b'9' => scanner.number()?,
            b'/' | b'-' | b',' => scanner.separator(Item::Slash),
            b':' | b'.' => scanner.separator(Item::Colon),
            _ if unit.is_ascii_alphabetic() => scanner.word(after_number)?,
            _ if locale == Locale::Japanese => scanner.japanese()?,
            _ => return Err(Refused::Mismatch),
        }
    }
}

impl Scanner<'_> {
    /// 区切りの一文字を読む。
    ///
    /// # 契約
    /// - 後: 一文字進んで `item` を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&mut Self, Item))]
    fn separator(&mut self, item: Item) {
        self.cursor.step();
        self.items.push(item);
    }

    /// 数と、日本語ならその後の字を読む。
    ///
    /// # 契約
    /// - 拒む: 31 ビットに入らない数は DISP_E_TYPEMISMATCH
    /// - 後: 先頭の 0 は数えない @test(sake::guests varday::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読み進めた後で止まる
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Refused>)]
    fn number(&mut self) -> Result<(), Refused> {
        let digits = self.cursor.digits(10);
        let value = digits.iter().fold(0u32, |sum, &digit| sum.saturating_mul(10).saturating_add(u32::from(digit)));
        if i32::try_from(value).is_err() {
            return Err(Refused::Mismatch);
        }
        let part = if self.cursor.locale() == Locale::Japanese { self.part() } else { None };
        self.items.push(part.map_or(Item::Number(value), |part| Item::Part(part, value)));
        Ok(())
    }

    /// 空白の後の、年月日時分秒の字を読む。
    ///
    /// # 契約
    /// - 拒む: 次がどの字でもなければ `None` で、進めない
    /// - 後: その字
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&mut Self) -> Option<Part>)]
    fn part(&mut self) -> Option<Part> {
        let mut ahead = self.cursor.clone();
        ahead.blanks();
        let (_, part) = PARTS.iter().find(|(unit, _)| ahead.word(unit))?;
        self.cursor = ahead;
        Some(*part)
    }

    /// 英字の綴りを読む。`after_number` は、すぐ前に数が在るか。
    ///
    /// # 契約
    /// - 拒む: 月でも印でも元号でもなければ DISP_E_TYPEMISMATCH、英語で始めの印に続く名前は `Case`
    /// - 後: 規則はこのファイルの先頭 @test(sake::guests varday::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読み進めた後で止まる
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&mut Self, bool) -> Result<(), Refused>)]
    fn word(&mut self, after_number: bool) -> Result<(), Refused> {
        let word = self.cursor.letters();
        if let Some(month) = month(&word) {
            return if after_number { Err(Refused::Mismatch) } else { self.month(month) };
        }
        let english = self.cursor.locale() == Locale::English;
        let first = self.items.is_empty();
        let (half, rest) = match (word.as_str(), word.split_at_checked(2)) {
            ("a", _) => (Half::Morning, ""),
            ("p", _) => (Half::Afternoon, ""),
            (_, Some(("am", rest))) => (Half::Morning, rest),
            (_, Some(("pm", rest))) => (Half::Afternoon, rest),
            _ => {
                let era = ERAS.iter().find(|(letter, ..)| !english && *letter == word).ok_or(Refused::Mismatch)?;
                self.items.push(Item::Era(era.3));
                return Ok(());
            }
        };
        self.items.push(Item::Half(half));
        self.apart = if english { first } else { word.len() == 1 };
        if rest.is_empty() {
            return Ok(());
        }
        if english && first {
            return Err(Refused::Case(Oleaut32Case::DateMarkBeforeName));
        }
        self.month(month(rest).ok_or(Refused::Mismatch)?)
    }

    /// 名前で書いた月 `month` を足し、すぐ後の点を読む。
    ///
    /// # 契約
    /// - 拒む: 点の後に、空白でも日の区切りでもない文字が続けば DISP_E_TYPEMISMATCH
    /// - 後: 次の数字は離して書く @test(sake::guests varday::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読み進めた後で止まる
    ///
    /// 篩型で絞らない: 月は覚えるだけ
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Refused>)]
    fn month(&mut self, month: u32) -> Result<(), Refused> {
        self.items.push(Item::Month(month));
        self.apart = true;
        if self.cursor.word(".") {
            let mut ahead = self.cursor.clone();
            if !(ahead.done() || ahead.blanks() || matches!(ahead.ascii(), Some(b'/' | b'-' | b','))) {
                return Err(Refused::Mismatch);
            }
        }
        Ok(())
    }

    /// 日本語の字を読む。
    ///
    /// # 契約
    /// - 拒む: 午前・午後・元号・元年のどれでもなければ DISP_E_TYPEMISMATCH
    /// - 後: 元年は元号のすぐ後だけで、1 年になる @test(sake::guests varjapan::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読み進めた後で止まる
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Refused>)]
    fn japanese(&mut self) -> Result<(), Refused> {
        let item = if self.cursor.word("午前") {
            Item::Half(Half::Morning)
        } else if self.cursor.word("午後") {
            Item::Half(Half::Afternoon)
        } else if matches!(self.items.last(), Some(Item::Era(_))) && self.cursor.word("元") && self.part() == Some(Part::Year) {
            Item::Part(Part::Year, 1)
        } else {
            let (_, _, rest, before) = ERAS.iter().find(|(_, first, ..)| self.cursor.word(first)).ok_or(Refused::Mismatch)?;
            self.cursor.word(rest);
            Item::Era(*before)
        };
        self.items.push(item);
        Ok(())
    }
}
