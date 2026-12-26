//! RICHEDIT の行の分け方と並べ方、選択、書式。余白と行の高さと書式は Windows 実機 (808、guest/sfxrich.ja-golden。見える
//! RICHEDIT は CI の Windows Server 2025、guest/sfxpress.golden) で測った。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use core::ops::Range;

use sake_geom::Size;
use sake_num::{Absent, OrAbsent};
use sake_raster::gdi::region::Area;

/// CHARFORMATA の大きさ。
pub const FORMAT_SIZE: u32 = 60;
/// CHARFORMATA の dwMask の答え (CFM_BOLD・ITALIC・UNDERLINE・STRIKEOUT・PROTECTED・LINK・SIZE・COLOR・FACE・OFFSET・CHARSET)。
pub const WHOLE_MASK: u32 = 0xF800_003F;
/// LOGFONTA の大きさ。
pub const LOGFONT_LEN: usize = 60;
/// 行の終わり。
const BREAK: &[u8] = b"\r\n";
/// クライアントの左と上の余白。
const MARGIN: i64 = 1;
/// 1 画素の twip の数 (96 DPI)。
const TWIPS: u32 = 15;
/// LOGFONTA の書体の名前の位置。
const FACE_AT: usize = 28;
/// CFE_AUTOCOLOR。
const AUTO_COLOR: u32 = 0x4000_0000;
/// FW_NORMAL。
const NORMAL_WEIGHT: u32 = 400;
/// SHIFTJIS_CHARSET。
const SHIFTJIS: u8 = 128;

/// 行の置き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rows {
    /// 行と行の間。
    pub height: i64,
    /// 行の上端から文字の上端まで。
    pub above: i64,
}

impl Rows {
    /// 文字の組 `charset`・文字の高さ `text` (tmHeight) の行の置き方。
    ///
    /// # 契約
    /// - 後: 日本語 (128) は、高さの 15 % (四捨五入) の余白を上と下に足す (guest/sfxrich.ja-golden: 12 で 16)。他は文字の高さのまま (guest/sfxpress.golden) @kani(user_rich_rows) @test(sake::guests richja::the_default_host_matches_windows) @test(sake::guests sfxpress::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 高さはどの値でも (飽和する)
    #[must_use]
    pub const fn of(charset: u8, text: i64) -> Self {
        let above = if charset == SHIFTJIS { text.saturating_mul(15).saturating_add(50).wrapping_div(100) } else { 0 };
        Self { height: text.saturating_add(above.saturating_mul(2)), above }
    }
}

/// 高さ `height`・太さ `weight` と、斜体・下線・打ち消し線 `decorations` の文字の、CHARFORMATA の初めの六つの語。
///
/// # 契約
/// - 拒む: FW_NORMAL でない太さ、斜体・下線・打ち消し線 (Windows で測っていない)、twip が 32 ビットを超える高さは `None`
/// - 後: 大きさ、全ての欄の印、自動の色の印、twip の高さ、0 の持ち上げと色 (guest/sfxrich.ja-golden の format) @kani(user_rich_format) @test(sake::guests sfxpress::the_default_host_matches_windows)
///
/// 篩型で絞らない: 書体はどの値でも (測った形だけを通す)
const fn format_head(height: i32, weight: u32, decorations: (u8, u8, u8)) -> Option<[u32; 6]> {
    let (NORMAL_WEIGHT, (0, 0, 0)) = (weight, decorations) else { return None };
    match height.unsigned_abs().checked_mul(TWIPS) {
        Some(twips) => Some([FORMAT_SIZE, WHOLE_MASK, AUTO_COLOR, twips, 0, 0]),
        None => None,
    }
}

/// 論理フォント `logfont` (LOGFONTA) の文字の CHARFORMATA を、名前の終わりの 0 まで。
///
/// # 契約
/// - 拒む: FW_NORMAL でない太さ、斜体・下線・打ち消し線、twip が 32 ビットを超える高さは `None`
/// - 後: 頭の六つの語に、LOGFONTA の文字の組・幅の種類・名前を続けた並び。名前の終わりの 0 より後ろは無い (guest/sfxpress.golden の format.rest) @test(the_format_ends_at_the_end_of_the_face) @test(the_format_carries_the_height_and_the_face)
///
/// 篩型で絞らない: 書体はどの値でも (測った形だけを通す)
#[must_use]
pub fn format_bytes(logfont: &[u8; LOGFONT_LEN]) -> Option<Vec<u8>> {
    let word = |at: usize| logfont.get(at..at.checked_add(4)?)?.try_into().ok().map(u32::from_le_bytes);
    let [italic, underline, strike_out, charset] = word(20)?.to_le_bytes();
    let [_, _, _, pitch] = word(24)?.to_le_bytes();
    let head = format_head(word(0)?.cast_signed(), word(16)?, (italic, underline, strike_out))?;
    let mut bytes = Vec::new();
    for word in head {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(&[charset, pitch]);
    for &byte in logfont.get(FACE_AT..)? {
        if byte == 0 {
            break;
        }
        bytes.push(byte);
    }
    bytes.push(0);
    Some(bytes)
}

/// 行: 始めのバイトの位置と、行の終わりを除いた文字。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// 始めのバイトの位置。
    pub start: usize,
    /// 文字。
    pub text: Vec<u8>,
}

/// 文字 `text` の行。
///
/// # 契約
/// - 後: CR LF で切った行。終わりが CR LF なら空の行で終わる @test(the_lines_end_at_the_breaks) @test(the_lines_join_back_to_the_text)
///
/// 篩型で絞らない: 文字はどの並びでも (切るだけ)
#[must_use]
pub fn lines(text: &[u8]) -> Vec<Line> {
    let mut found = Vec::new();
    let mut start = 0usize;
    while let Some(rest) = text.get(start..) {
        let Some(len) = rest.windows(2).position(|pair| pair == BREAK) else {
            found.push(Line { start, text: rest.to_vec() });
            break;
        };
        found.push(Line { start, text: rest.iter().take(len).copied().collect() });
        start = start.saturating_add(len).saturating_add(BREAK.len());
    }
    found
}

/// 文字 `text` の、UTF-16 の単位の数と、文字の始めのバイトの位置 `at` の次の文字の始め。`lead` は二バイトの文字の始めのバイトの
/// 見分け方 (一バイトずつなら `None`)。
///
/// # 契約
/// - 後: `at` が文字の途中なら次の文字の始め、始めならそのまま @test(the_characters_are_counted_by_their_lead_bytes) @test(a_position_moves_to_the_next_character)
///
/// 篩型で絞らない: 切れ端はどの長さでも (数えるだけ)
fn characters(text: &[u8], lead: Option<fn(u8) -> bool>, at: usize) -> (u32, usize) {
    let (mut units, mut place, mut next) = (0u32, 0usize, None);
    while let Some(&byte) = text.get(place) {
        if place >= at && next.is_none() {
            next = Some(place);
        }
        let wide = lead.is_some_and(|lead| lead(byte));
        place = place.saturating_add(if wide { 2 } else { 1 });
        units = units.saturating_add(1);
    }
    (units, next.absent(Absent::NotFound, place))
}

/// EM_SETSEL の後の選択。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selected {
    /// 空の文字の全体を選んでいるか。
    pub whole: bool,
    /// 選択の終わりの位置 (UTF-16 の単位)。
    pub end: u32,
}

/// 文字 `text` の EM_SETSEL (`chosen.start`, `chosen.end`)。`lead` は二バイトの文字の見分け方。
///
/// # 契約
/// - 拒む: 空の文字の全体 (0, -1) と、文字の終わりから後ろの空の選択の他 (Windows で測っていない) は `None`
/// - 後: 終わりの位置は UTF-16 の単位の数。空の文字の全体は、二バイトの文字のあるコードページなら終わりの段落の印も数えて 2、他は 0 @test(only_the_tail_or_the_empty_whole_is_selected)
///
/// 篩型で絞らない: 位置はどの値でも (比べるだけ)
#[must_use]
pub fn selected(text: &[u8], lead: Option<fn(u8) -> bool>, chosen: Range<u32>) -> Option<Selected> {
    let (units, _) = characters(text, lead, 0);
    if text.is_empty() && chosen == (0..u32::MAX) {
        return Some(Selected { whole: true, end: if lead.is_some() { 2 } else { 0 } });
    }
    let tail = chosen.start == chosen.end && chosen.end >= units && chosen.end <= i32::MAX.cast_unsigned();
    tail.then_some(Selected { whole: false, end: units })
}

/// 文字 `old` の後ろに `added` を、上限 `limit` バイトの欄へ足せるか。
///
/// # 契約
/// - 後: 合わせた長さが上限以下で、`added` に CR LF でない CR と LF が無ければ真 @test(only_whole_breaks_within_the_limit_are_appended)
///
/// 篩型で絞らない: 文字と上限はどの値でも (比べるだけ)
#[must_use]
pub fn appendable(old: &[u8], added: &[u8], limit: usize) -> bool {
    let torn = lines(added).iter().any(|line| line.text.iter().any(|byte| BREAK.contains(byte)));
    !torn && old.len().saturating_add(added.len()) <= limit
}

/// EM_GETSEL の答え: 始めと終わりがどちらも `end`。
///
/// # 契約
/// - 後: 下位と上位の語がどちらも `end` @test(both_words_are_the_end)
///
/// 篩型で絞らない: 位置はどの値でも (写すだけ)
#[must_use]
pub fn both_words(end: u16) -> u32 {
    u32::from(end) << 16 | u32::from(end)
}

/// 幅 `width` の文字の右の位置 (クライアントの座標)。
///
/// # 契約
/// - 後: 左の余白 + 幅 @test(the_rows_are_stacked_below_the_margin)
///
/// 篩型で絞らない: 幅はどの値でも (飽和する)
#[must_use]
pub const fn across(width: i64) -> i64 {
    MARGIN.saturating_add(width)
}

/// 並べた行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// 行。
    pub line: Line,
    /// 文字の幅。
    pub wide: i64,
    /// 行の上端 (クライアントの座標)。
    pub top: i64,
}

/// 行を並べた RICHEDIT。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    /// 上からの行。
    pub placed: Vec<Row>,
    /// 行の置き方。
    rows: Rows,
    /// 次の行の上端。
    bottom: i64,
}

impl Page {
    /// 行の置き方 `rows` の、行の無いページ。
    ///
    /// # 契約
    /// - 後: 次の行は上の余白の下 @test(the_rows_are_stacked_below_the_margin)
    ///
    /// 篩型で絞らない: 置き方はどの値でも (持つだけ)
    #[must_use]
    pub const fn new(rows: Rows) -> Self {
        Self { placed: Vec::new(), rows, bottom: MARGIN }
    }

    /// 文字の幅が `wide` の行 `line` を、大きさ `client` のクライアントの下に足す。
    ///
    /// # 契約
    /// - 拒む: 左右の余白を足した幅がクライアントを超える (折り返すか巻く) 行は `None`
    /// - 後: 前の行の下に並ぶ @test(the_rows_are_stacked_below_the_margin)
    ///
    /// 篩型で絞らない: 幅はどの値でも (飽和する)
    #[must_use]
    pub fn push(&mut self, line: Line, wide: i64, client: Size<i64>) -> Option<()> {
        if wide.saturating_add(MARGIN.saturating_mul(2)) > client.width {
            return None;
        }
        self.placed.push(Row { line, wide, top: self.bottom });
        self.bottom = self.bottom.saturating_add(self.rows.height);
        Some(())
    }

    /// 高さ `height` のクライアントに全ての行が入るか。
    ///
    /// # 契約
    /// - 後: 最後の行の下端が高さ以下なら真 @test(the_rows_are_stacked_below_the_margin)
    ///
    /// 篩型で絞らない: 高さはどの値でも (比べるだけ)
    #[must_use]
    pub const fn fits(&self, height: i64) -> bool {
        self.bottom <= height
    }

    /// バイトの位置 `index` のある行と、その行の位置の手前の文字。`lead` は二バイトの文字の見分け方。
    ///
    /// # 契約
    /// - 拒む: 行の無いページは `None`
    /// - 後: 始めが `index` 以下の最後の行と、位置の手前の文字。二バイトの文字の途中は次の文字の手前 @test(the_text_before_a_position_is_on_its_row)
    ///
    /// 篩型で絞らない: 位置はどの値でも (表を引くだけ)
    #[must_use]
    pub fn upto(&self, index: usize, lead: Option<fn(u8) -> bool>) -> Option<(&Row, &[u8])> {
        let row = self.placed.iter().rfind(|row| row.line.start <= index)?;
        let (_, end) = characters(&row.line.text, lead, index.saturating_sub(row.line.start));
        Some((row, row.line.text.get(..end)?))
    }

    /// 行 `row` の文字の左上。
    ///
    /// # 契約
    /// - 後: 左の余白と、行の上端の下の余白 @test(the_rows_are_stacked_below_the_margin)
    ///
    /// 篩型で絞らない: 行はどの値でも (飽和する)
    #[must_use]
    pub const fn origin(&self, row: &Row) -> (i64, i64) {
        (MARGIN, row.top.saturating_add(self.rows.above))
    }

    /// 文字の終わりのキャレット。
    ///
    /// # 契約
    /// - 拒む: 行の無いページは `None`
    /// - 後: 最後の行の文字の右の、幅 1・行の高さの矩形 @test(the_caret_follows_the_last_row)
    #[must_use]
    pub fn caret(&self) -> Option<Area> {
        let row = self.placed.last()?;
        let left = across(row.wide);
        Some(Area { left, top: row.top, right: left.saturating_add(1), bottom: row.top.saturating_add(self.rows.height) })
    }
}
