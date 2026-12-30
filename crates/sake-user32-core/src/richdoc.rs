//! RichEdit20A の文書の並べ方: 段落を幅で行に分け、リンクを見つける。
//!
//! 808 の日本語版 Windows (guest/wizlines.ja-golden と guest/wizrich.ja-golden。MS PGothic の 12 ピクセル):
//! - 行は、クライアントの左右を 1 ずつ残した幅に入るだけ詰める。行の終わりの空白は幅に数えない。
//! - 段落の終わりは CR LF か、一つだけの CR か LF。最後の終わりの後にも空の行が一つある。
//! - 行の高さは、書体の高さのままの 12。日本語の文字のある最初の行からは 16 で、文字は行の上端から 2 だけ下。最後の空の行だけは 12 のまま。
//! - 日本語の文書を読んだ欄にまた読ませると、ASCII だけの文書の行も全て 16。

use core::ops::Range;

use sake_geom::Size;
use sake_num::{Absent, OrAbsent};

use crate::drawtext::TabStep;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// クライアントの縁から文書まで。
pub const MARGIN: i32 = 1;
/// DEFAULT_GUI_FONT (一行の高さは 13 か 14) と既定のフォント (16) の一行の高さの、余裕を持たせた上限。
pub const TALL_ROW: i32 = 24;
/// DEFAULT_GUI_FONT と既定のフォントの一文字の幅の上限 (高さを越える幅の文字は無い)。
pub const WIDE_LETTER: i32 = 16;
/// 文字の升の上端から、リンクの下線まで。
const LINK_LINE: i64 = 11;

/// 並べられない文書の理由 (どれも Windows で測っていない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 分け方を測っていない文字の所で分ける行。
    Wrap,
    /// 高さを測っていない行。
    Line,
    /// 桁の溢れる文書。
    TooLarge,
    /// 終わり方を測っていないリンク。
    Link,
}

/// 扱う書体の高さ (tmHeight)。
pub const CELL: i32 = 12;
/// 日本語の文書の行の、文字の上と下に足す高さ。
const LEADING: i32 = 2;
/// 日本語のある行の高さ。
const TALL_CELL: i32 = 16;
const _: () = assert!(TALL_CELL == CELL + 2 * LEADING, "上下に LEADING ずつ空ける");
/// タブの止まる幅 (半インチ)。
pub const TAB_STOP: i32 = 48;
/// 段落の終わり。
pub const END: u16 = 0x0D;
/// タブ。
pub const TAB: u16 = 0x09;
/// 空白。
const SPACE: u16 = 0x20;

/// 一つの行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    /// 最初の文字の位置。
    pub head: usize,
    /// 文字の数 (段落の終わりは数えない)。
    pub count: usize,
    /// 文書の上端からの、文字の升の上端。
    pub cell: i32,
}

/// 並べた文書。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Laid {
    /// 上から順の行。
    pub rows: Vec<Row>,
    /// 全ての行の高さの和。
    pub height: i32,
}

/// 行を分けるときの文字の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    /// 空白。
    Blank,
    /// タブ。
    Tab,
    /// ASCII の英数字と、語の中に続く記号。
    Word,
    /// ASCII のハイフン。
    Hyphen,
    /// かな・漢字と、全角の英数字と、続けられる記号。
    Wide,
    /// 行の頭に来られない ASCII の記号で、後ろの英数字とも離れないもの。
    Inner,
    /// 行の頭に来られない ASCII の記号で、後ろの英数字とは離れるもの。
    Shut,
    /// 読点と句点。
    Stop,
    /// 行の頭に来られない、他の全角と半角カナの文字。
    Closing,
    /// 行の終わりに来られない文字。
    Opening,
    /// 前とも後ろとも離れない ASCII の引用符。
    Quote,
    /// 後ろのかなと漢字とは離れる `>`。
    Right,
}

/// 文字 `letter` の種類。行の分け方を測っていない文字は `None`。
///
/// # 契約
/// - 拒む: 測っていない文字は `None`
/// - 後: 上の列挙子の通り @kani(user_document_class) @test(sake::guests japan::wizlines::the_japanese_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(u16) -> Option<Class>)]
const fn class_of(letter: u16) -> Option<Class> {
    Some(match letter {
        SPACE => Class::Blank,
        TAB => Class::Tab,
        // 0〜9 A〜Z a〜z # & * + = @ _ ~
        0x30..=0x39 | 0x41..=0x5A | 0x61..=0x7A | 0x23 | 0x26 | 0x2A | 0x2B | 0x3D | 0x40 | 0x5F | 0x7E => Class::Word,
        0x2D => Class::Hyphen,
        // , . / : ;
        0x2C | 0x2E | 0x2F | 0x3A | 0x3B => Class::Inner,
        // ! % ) ? ] }
        0x21 | 0x25 | 0x29 | 0x3F | 0x5D | 0x7D => Class::Shut,
        // " '
        0x22 | 0x27 => Class::Quote,
        0x3E => Class::Right,
        // 、。と半角の ｡､
        0x3001 | 0x3002 | 0xFF61 | 0xFF64 => Class::Stop,
        // ° ’ ” ℃ 々 〉 》 」 』 】 〕 ゛ ゜ ゝ ゞ ・ ー ヽ ヾ
        0x00B0 | 0x2019 | 0x201D | 0x2103 | 0x3005 | 0x3009 | 0x300B | 0x300D | 0x300F | 0x3011 | 0x3015 | 0x309B..=0x309E | 0x30FB..=0x30FE
        // 小さなひらがなとカタカナ (ぁぃぅぇぉっゃゅょゎ と ヵヶ)
        | 0x3041 | 0x3043 | 0x3045 | 0x3047 | 0x3049 | 0x3063 | 0x3083 | 0x3085 | 0x3087 | 0x308E
        | 0x30A1 | 0x30A3 | 0x30A5 | 0x30A7 | 0x30A9 | 0x30C3 | 0x30E3 | 0x30E5 | 0x30E7 | 0x30EE | 0x30F5 | 0x30F6
        // ！ ％ ） ， ． ： ； ？ ］ ｝ と半角の ｣ ･ ｧ〜ｰ ﾞ ﾟ
        | 0xFF01 | 0xFF05 | 0xFF09 | 0xFF0C | 0xFF0E | 0xFF1A | 0xFF1B | 0xFF1F | 0xFF3D | 0xFF5D
        | 0xFF63 | 0xFF65 | 0xFF67..=0xFF70 | 0xFF9E | 0xFF9F => Class::Closing,
        // $ ( < [ { と ‘ “ 〈 《 「 『 【 〔 ＄ （ ［ ｛ ￥ ｢
        0x24 | 0x28 | 0x3C | 0x5B | 0x7B
        | 0x2018 | 0x201C | 0x3008 | 0x300A | 0x300C | 0x300E | 0x3010 | 0x3014 | 0xFF04 | 0xFF08 | 0xFF3B | 0xFF5B | 0xFFE5 | 0xFF62 => Class::Opening,
        // ― ‥ … ※ 全角の空白、かな、漢字、＃ ＠ ～、全角の英数字、半角のカナ
        0x2015 | 0x2025 | 0x2026 | 0x203B | 0x3000 | 0x3042..=0x3093 | 0x30A2..=0x30F4 | 0x4E00..=0x9FFF
        | 0xFF03 | 0xFF20 | 0xFF5E | 0xFF10..=0xFF19 | 0xFF21..=0xFF3A | 0xFF41..=0xFF5A | 0xFF66 | 0xFF71..=0xFF9D => Class::Wide,
        _ => return None,
    })
}

/// 種類 `before` と `after` の文字の間で行を分けられるか。測っていない組は `None`。
///
/// # 契約
/// - 拒む: 測っていない組は `None`
/// - 後: 空白とハイフンの後と、かなと漢字の前後 (行の頭か終わりに来られない文字の側を除く) は真、語の中と、行の頭に来られない文字の前と、行の終わりに来られない文字の後ろは偽 @kani(user_document_splits)
#[must_use]
#[flux_rs::spec(fn(Class, Class) -> Option<bool>)]
const fn splits(before: Class, after: Class) -> Option<bool> {
    match (before, after) {
        (Class::Tab | Class::Quote, Class::Wide)
        | (_, Class::Blank)
        | (Class::Wide, Class::Hyphen | Class::Inner | Class::Shut | Class::Stop | Class::Closing | Class::Quote)
        | (Class::Word, Class::Word | Class::Hyphen | Class::Inner | Class::Shut)
        | (Class::Hyphen, Class::Hyphen)
        | (Class::Inner, Class::Word | Class::Inner)
        | (Class::Shut, Class::Shut)
        | (Class::Stop, Class::Word)
        | (Class::Stop | Class::Closing, Class::Stop | Class::Closing)
        | (Class::Opening, Class::Word | Class::Wide | Class::Opening) => Some(false),
        (Class::Blank, Class::Word | Class::Wide | Class::Opening | Class::Shut | Class::Stop)
        | (Class::Wide, Class::Word | Class::Wide | Class::Opening | Class::Tab)
        | (Class::Word | Class::Stop, Class::Opening)
        | (Class::Hyphen, Class::Word | Class::Wide)
        | (Class::Word | Class::Shut | Class::Inner | Class::Stop | Class::Closing | Class::Right, Class::Wide)
        | (Class::Shut, Class::Word) => Some(true),
        (_, Class::Right)
        | (Class::Right | Class::Tab | Class::Quote, Class::Word | Class::Hyphen | Class::Inner | Class::Shut | Class::Stop | Class::Closing | Class::Opening | Class::Quote | Class::Tab)
        | (Class::Blank, Class::Hyphen | Class::Inner | Class::Closing | Class::Quote | Class::Tab)
        | (Class::Word, Class::Stop | Class::Closing | Class::Quote | Class::Tab)
        | (Class::Hyphen, Class::Inner | Class::Shut | Class::Stop | Class::Closing | Class::Opening | Class::Quote | Class::Tab)
        | (Class::Inner, Class::Hyphen | Class::Shut | Class::Stop | Class::Closing | Class::Opening | Class::Quote | Class::Tab)
        | (Class::Shut, Class::Hyphen | Class::Inner | Class::Stop | Class::Closing | Class::Opening | Class::Quote | Class::Tab)
        | (Class::Stop, Class::Hyphen | Class::Inner | Class::Shut | Class::Quote | Class::Tab)
        | (Class::Closing, Class::Word | Class::Hyphen | Class::Inner | Class::Shut | Class::Opening | Class::Quote | Class::Tab)
        | (Class::Opening, Class::Hyphen | Class::Inner | Class::Shut | Class::Stop | Class::Closing | Class::Quote | Class::Tab) => None,
    }
}

/// 文字 `before` と `after` の間で行を分けられるか。測っていない文字か組は `None`。
///
/// # 契約
/// - 拒む: 測っていない文字か組は `None`
/// - 後: 二つの種類 ([`class_of`]) の [`splits`] @test(sake::guests japan::wizlines::the_japanese_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(u16, u16) -> Option<bool>)]
const fn splits_between(before: u16, after: u16) -> Option<bool> {
    match (class_of(before), class_of(after)) {
        (Some(before), Some(after)) => splits(before, after),
        (None, _) | (_, None) => None,
    }
}

/// 文書のバイトから読んだ文字 `units` の段落の終わりを、一つずつの CR にした並び。
///
/// # 契約
/// - 後: CR LF と、一つだけの CR と LF が、一つの CR になる @test(paragraph_ends_become_one_letter)
#[must_use]
#[flux_rs::spec(fn(&[u16]) -> Vec<u16>)]
pub fn letters(units: &[u16]) -> Vec<u16> {
    let mut found = Vec::with_capacity(units.len());
    let mut previous = 0;
    for unit in units {
        match *unit {
            0x0A if previous == END => {}
            0x0A | END => found.push(END),
            other => found.push(other),
        }
        previous = *unit;
    }
    found
}

/// 日本語の書体で書く文字か (ASCII でない文字)。
///
/// # 契約
/// - 後: ASCII なら偽 @test(the_line_heights_of_a_document)
#[must_use]
#[flux_rs::spec(fn(u16) -> bool)]
const fn japanese(letter: u16) -> bool {
    letter >= 0x80
}

/// 文書を並べる条件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page {
    /// 行に入る幅。
    pub limit: i32,
    /// 前にも日本語の文書を読んでいるか (全ての行が日本語の高さになる)。
    pub kept: bool,
}

/// 文字 `letters` (幅は同じ位置の `widths`) を `page` に並べる。
///
/// # 契約
/// - 拒む: 分け方を測っていない文字の所で分ける行は Refusal::Wrap、行の高さを測っていない文書 (二行目からが日本語になる段落と、前にも日本語の文書を読んだ欄の、最後の空の行) は Refusal::Line、桁の溢れる文書は Refusal::TooLarge
/// - 後: 上から順の行と、その高さの和。段落の終わりと、最後の終わりの後の空の行も数える。最初の日本語の文字のある行からが日本語の高さで、最後の空の行だけは書体の高さ @test(the_line_heights_of_a_document) @test(sake::guests japan::wizlines::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&[u16], &[i32], Page) -> Result<Laid, Refusal>)]
pub fn lay(letters: &[u16], widths: &[i32], page: Page) -> Result<Laid, Refusal> {
    let (mut rows, mut top) = (Vec::new(), 0i32);
    let (mut head, mut tall) = (0, page.kept);
    loop {
        let rest = letters.get(head..).absent_default(Absent::PastEnd);
        let paragraph = rest.iter().take_while(|letter| **letter != END).count();
        let mut at = head;
        let stop = head.saturating_add(paragraph);
        let last = paragraph == rest.len();
        if last && paragraph == 0 && page.kept {
            return Err(Refusal::Line);
        }
        loop {
            let span = at..stop;
            let row = letters.get(span.clone()).absent_default(Absent::PastEnd);
            let count = fitting(row, widths.get(span).absent_default(Absent::PastEnd), page.limit)?;
            if !tall && row.get(..count).absent_default(Absent::PastEnd).iter().any(|letter| japanese(*letter)) {
                if at != head {
                    return Err(Refusal::Line);
                }
                tall = true;
            }
            let leading = if tall && !(last && paragraph == 0) { LEADING } else { 0 };
            rows.push(Row { head: at, count, cell: top.checked_add(leading).ok_or(Refusal::TooLarge)? });
            top = top.checked_add(if leading == 0 { CELL } else { TALL_CELL }).ok_or(Refusal::TooLarge)?;
            at = at.saturating_add(count);
            if at >= stop {
                break;
            }
        }
        if last {
            return Ok(Laid { rows, height: top });
        }
        head = stop.saturating_add(1);
    }
}

/// 段落の残り `letters` の、幅 `limit` の行に入る文字の数。
///
/// # 契約
/// - 拒む: 分け方を測っていない文字の所で分けるなら Refusal::Wrap、桁が溢れれば Refusal::TooLarge
/// - 後: 残りが空なら 0、他は 1 以上。入りきらなければ、入る所までの最後の分けられる所まで (無ければ入る所まで) @test(sake::guests japan::wizlines::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&[u16], &[i32], i32) -> Result<usize, Refusal>)]
fn fitting(letters: &[u16], widths: &[i32], limit: i32) -> Result<usize, Refusal> {
    let (mut x, mut split) = (0i32, Ok(None));
    let mut previous = None;
    for (at, (letter, width)) in letters.iter().zip(widths).enumerate() {
        if let Some(before) = previous {
            match splits_between(before, *letter) {
                Some(true) => split = Ok(Some(at)),
                Some(false) => {}
                None => split = Err(Refusal::Wrap),
            }
        }
        let end = if *letter == TAB { tab_after(x) } else { x.checked_add(*width) }.ok_or(Refusal::TooLarge)?;
        if end > limit && *letter != SPACE && at != 0 {
            return Ok(split?.absent(Absent::NotFound, at));
        }
        x = end;
        previous = Some(*letter);
    }
    Ok(letters.len())
}

/// 位置 `x` の後のタブの止まる所。
///
/// # 契約
/// - 拒む: 負の位置と、溢れる位置は `None`
/// - 後: `x` より大きい、最初の [`TAB_STOP`] の倍数 @kani(user_document_tab)
#[must_use]
#[flux_rs::spec(fn(i32) -> Option<i32>)]
pub const fn tab_after(x: i32) -> Option<i32> {
    TabStep::pixels(TAB_STOP).after(x)
}

/// リンクを始める並び。
const SCHEMES: [&str; 5] = ["http://", "https://", "ftp://", "mailto:", "www."];

/// 文書 `letters` のリンクの範囲。
///
/// # 契約
/// - 拒む: 終わり方を測っていないリンク (英数字と / の他で終わるもの、測っていない記号の続くもの) は Refusal::Link
/// - 後: 語の頭の [`SCHEMES`] の一つから、英数字と `/ . : _ ? = @` の続く所まで @test(links_end_where_they_were_measured)
#[flux_rs::spec(fn(&[u16]) -> Result<Vec<Range<usize>>, Refusal>)]
pub fn links(letters: &[u16]) -> Result<Vec<Range<usize>>, Refusal> {
    let mut found = Vec::new();
    let mut at = 0;
    let mut inside_word = false;
    while let Some(rest) = letters.get(at..).filter(|rest| !rest.is_empty()) {
        let starts = !inside_word && SCHEMES.iter().any(|scheme| rest.len() > scheme.len() && scheme.bytes().zip(rest).all(|(byte, letter)| u16::from(byte) == *letter));
        if starts {
            let length = rest.iter().take_while(|letter| linked(**letter)).count();
            let whole = rest.get(..length).and_then(<[u16]>::last).is_some_and(|letter| alphanumeric(*letter) || *letter == u16::from(b'/'));
            let next = rest.get(length).copied();
            if !whole || !next.is_none_or(|letter| matches!(letter, SPACE | TAB | END | 0x29) || letter >= 0x80) {
                return Err(Refusal::Link);
            }
            found.push(at..at.saturating_add(length));
            at = at.saturating_add(length);
            inside_word = false;
            continue;
        }
        inside_word = rest.first().is_some_and(|letter| alphanumeric(*letter));
        at = at.saturating_add(1);
    }
    Ok(found)
}

/// ASCII の英数字か。
///
/// # 契約
/// - 後: 0〜9・A〜Z・a〜z なら真 @kani(user_document_link_letters)
#[must_use]
#[flux_rs::spec(fn(u16) -> bool)]
const fn alphanumeric(letter: u16) -> bool {
    matches!(letter, 0x30..=0x39 | 0x41..=0x5A | 0x61..=0x7A)
}

/// リンクの中に続くと測った文字か。
///
/// # 契約
/// - 後: 英数字と `/ . : _ ? = @` なら真 @kani(user_document_link_letters)
#[must_use]
#[flux_rs::spec(fn(u16) -> bool)]
const fn linked(letter: u16) -> bool {
    alphanumeric(letter) || matches!(letter, 0x2E | 0x2F | 0x3A | 0x3D | 0x3F | 0x40 | 0x5F)
}

/// 文書の行の数と、一番長い段落の幅の上限。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    /// 行の数。
    pub rows: i32,
    /// 一番長い段落の幅。
    pub widest: i32,
}

/// 書体の幅を知らずに見積もる文書 `letters` の大きさ。一文字は [`WIDE_LETTER`]、タブは [`TAB_STOP`]。
///
/// # 契約
/// - 後: 行の数は段落の数、幅は一番長い段落の上限 @test(the_estimate_bounds_every_paragraph)
#[must_use]
pub fn estimate(letters: &[u16]) -> Extent {
    let (mut rows, mut widest) = (0i32, 0i32);
    for paragraph in letters.split(|letter| *letter == END) {
        let across = paragraph.iter().fold(0i32, |across, letter| across.saturating_add(if *letter == TAB { TAB_STOP } else { WIDE_LETTER }));
        rows = rows.saturating_add(1);
        widest = widest.max(across);
    }
    Extent { rows, widest }
}

/// 描くもの一つ。座標はウィンドウの左上から。
#[derive(Debug, PartialEq, Eq)]
pub enum Item {
    /// 左上 `at` に文字の範囲 `letters` を書く。
    Text {
        /// 左上 (x, y)。
        at: (i64, i64),
        /// 文字の範囲。
        letters: Range<usize>,
        /// リンクの色で書く。
        link: bool,
    },
    /// リンクの下線。
    Underline {
        /// 左。
        left: i64,
        /// 上。
        top: i64,
        /// 右。
        right: i64,
        /// 下。
        bottom: i64,
    },
}

/// 文書の文字と文字ごとの幅、並べた行、リンクの範囲。
#[derive(Clone, Copy, Debug)]
pub struct Shown<'a> {
    /// 文字。
    pub letters: &'a [u16],
    /// 同じ位置の文字の幅。
    pub widths: &'a [i32],
    /// 並べた行。
    pub rows: &'a [Row],
    /// リンクの範囲。
    pub links: &'a [Range<usize>],
}

/// 上端が `bottom` より上の行の、文字と下線を順に。
///
/// # 契約
/// - 拒む: 幅の和かタブの位置が溢れれば [`Refusal::TooLarge`]
/// - 後: リンクとタブで分けた文字の列と、リンクの下線。タブは次の止まる所へ進む @test(links_and_tabs_split_the_drawn_text) @test(sake::guests japan::wizrich::the_japanese_host_matches_windows)
pub fn items(Shown { letters, widths, rows, links }: Shown<'_>, bottom: i64) -> Result<Vec<Item>, Refusal> {
    let mut found = Vec::new();
    for &Row { head, count, cell } in rows {
        let top = i64::from(MARGIN).saturating_add(i64::from(cell));
        if top >= bottom {
            break;
        }
        let end = head.saturating_add(count);
        let (mut at, mut x) = (head, 0i32);
        while at < end {
            let link = links.iter().find(|link| link.contains(&at));
            let next = link.map(|link| link.end).absent_with(Absent::NotFound, || links.iter().map(|link| link.start).find(|start| *start > at).absent(Absent::NotFound, end)).min(end);
            let run = letters.get(at..next).absent_default(Absent::PastEnd);
            let words = run.iter().take_while(|letter| **letter != TAB).count();
            let left = i64::from(MARGIN).saturating_add(i64::from(x));
            for width in widths.get(at..at.saturating_add(words)).absent_default(Absent::PastEnd) {
                x = x.checked_add(*width).ok_or(Refusal::TooLarge)?;
            }
            if words > 0 {
                found.push(Item::Text { at: (left, top), letters: at..at.saturating_add(words), link: link.is_some() });
            }
            if link.is_some() {
                let line = top.saturating_add(LINK_LINE);
                found.push(Item::Underline { left, top: line, right: i64::from(MARGIN).saturating_add(i64::from(x)), bottom: line.saturating_add(1) });
            }
            at = at.saturating_add(words);
            if at < next {
                x = tab_after(x).ok_or(Refusal::TooLarge)?;
                at = at.saturating_add(1);
            }
        }
    }
    Ok(found)
}

/// 幅 `width` のクライアントに並べる条件。
///
/// # 契約
/// - 後: 左右の [`MARGIN`] を除いた幅と、前にも日本語の文書を読んだか (`kept`) @test(sake::guests japan::wizlines::the_japanese_host_matches_windows) @test(the_page_leaves_the_margins)
#[flux_rs::spec(fn(bool, i32) -> Page)]
#[must_use]
pub const fn page(kept: bool, width: i32) -> Page {
    Page { limit: width.saturating_sub(2 * MARGIN), kept }
}

/// 縦の棒を決める高さ。
#[derive(Clone, Copy, Debug)]
pub struct Heights {
    /// 文書。
    pub document: i32,
    /// クライアント。
    pub client: i32,
}

/// 高さ `height` の文書に、高さ `client` のクライアントで縦の棒が要るか。
///
/// # 契約
/// - 拒む: 棒が要るか測っていない高さ (ページの長さ) は `None`
/// - 後: 文書がページ (クライアントより 1 小さい) より高ければ真、低ければ偽 @kani(user_view_needs_bar)
#[must_use]
#[flux_rs::spec(fn(Heights) -> Option<bool>)]
pub const fn needs_bar(Heights { document: height, client }: Heights) -> Option<bool> {
    if height >= client {
        Some(true)
    } else if height < client.saturating_sub(1) {
        Some(false)
    } else {
        None
    }
}

/// `rows` 行の、一番長い段落の幅が `widest` を越えない文書が、幅 `width`・高さ `height` の欄に折り返さずに入り、縦の棒が要らないか。
///
/// # 契約
/// - 後: `widest` が左右の [`MARGIN`] の内側に入り、行の数 × [`TALL_ROW`] が `height` より小さければ真 @kani(user_view_roomy) @test(sake::guests japan::rich20ja::the_japanese_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(Extent, Size<i32>) -> bool)]
pub const fn roomy(Extent { rows, widest }: Extent, Size { width, height }: Size<i32>) -> bool {
    widest <= width.saturating_sub(2 * MARGIN) && rows.saturating_mul(TALL_ROW) < height
}
