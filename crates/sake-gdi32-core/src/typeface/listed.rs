//! 書体の列挙の測った表と、呼び戻しへ渡すバイト。表は build.rs が guest/ の出力から作る。

use sake_kernel32_core::codepage::{CodePage, wide};
use sake_kernel32_core::ctype::upper;
use sake_num::{Absent, OrAbsent};

mod wide_rows;

pub use self::wide_rows::{WideFamily, WideListed, listed_wide, measured_wide};

include!(concat!(env!("OUT_DIR"), "/fontlist_table.rs"));

/// ENUMLOGFONTA の名前の欄の大きさ (名前、全体の名前、形の名前)。
const FAMILY_ROOMS: [usize; 3] = [32, 64, 32];

/// NEWTEXTMETRICA の大きさ (TEXTMETRICA の 56 バイトと残りの 16 バイト)。
const FAMILY_METRIC_LEN: usize = 72;

/// ENUMLOGFONTEXA の各々の名前の欄の大きさ (名前、全体の名前、形の名前、文字集合の名前)。
const NAME_ROOMS: [usize; 4] = [32, 64, 32, 32];

/// NEWTEXTMETRICEXA の大きさ (TEXTMETRICA の 56 バイト、NEWTEXTMETRICA の残りの 16 バイト、FONTSIGNATURE の 24 バイト)。
const METRIC_LEN: usize = 96;

/// 測った列挙の一つの書体 (guest/fontenum.golden の一行)。寸法の語の並びは参照で持つ: 文字集合だけが違う書体の行は同じ並びを
/// 持ち、同じ並びは wasm の中に一度だけ置かれる (並びのまま持つと、3,240 行で約 530 KB になる)。
#[derive(Debug)]
pub struct Listed {
    /// FontType。
    pub kind: u32,
    /// LOGFONTA の名前。
    pub face: &'static [u8],
    /// 全体の名前 (elfFullName)。
    pub full: &'static [u8],
    /// 形の名前 (elfStyle)。
    pub style: &'static [u8],
    /// 文字集合の名前 (elfScript)。
    pub script: &'static [u8],
    /// LOGFONTA の名前の前の 7 語。
    pub font: &'static [u32; 7],
    /// TEXTMETRICA の、文字集合の語 ([`charset_word`]) の前の 13 語。
    pub metric: &'static [u32; 13],
    /// TrueType なら NEWTEXTMETRICA の残りの 4 語と FONTSIGNATURE の 6 語。
    pub truetype: Option<&'static [u32; 10]>,
}

/// 測った家族の列挙の一つの書体 (guest/fontfam.ja-golden の一行)。
#[derive(Debug)]
pub struct Family {
    /// FontType。
    pub kind: u32,
    /// LOGFONTA の名前。
    pub face: &'static [u8],
    /// 全体の名前 (elfFullName)。
    pub full: &'static [u8],
    /// 形の名前 (elfStyle)。
    pub style: &'static [u8],
    /// LOGFONTA の名前の前の 7 語。
    pub font: &'static [u32; 7],
    /// TEXTMETRICA の、文字集合の語 ([`charset_word`]) の前の 13 語。
    pub metric: &'static [u32; 13],
    /// TrueType なら NEWTEXTMETRICA の残りの 4 語。
    pub truetype: Option<&'static [u32; 4]>,
}

const _: () = assert!(size_of::<Listed>() <= 12 * size_of::<usize>(), "行は語の並びを参照で持つ (並びのまま持つと wasm が約 400 KB 大きくなる)");

const _: () = assert!(size_of::<Family>() <= 10 * size_of::<usize>(), "行は語の並びを参照で持つ (並びのまま持つと wasm が大きくなる)");

/// TEXTMETRICA の最後の語 (文字集合のバイトと 0 の詰め物): LOGFONTA の文字集合 (6 語目の一番上のバイト) と同じ。
///
/// # 契約
/// - 後: `font` の文字集合の番号 @test(sake::guests fontenum::the_default_host_matches_windows) @test(sake::guests japan::fontfam::the_japanese_host_matches_windows)
fn charset_word(font: &[u32; 7]) -> u32 {
    let [_, _, _, _, _, charset, _] = *font;
    let [_, _, _, charset] = charset.to_le_bytes();
    u32::from(charset)
}

/// NEWTEXTMETRICA (EX) の `len` バイト: TEXTMETRICA の 13 語、文字集合の語、TrueType の残りの語 `rest`、後ろは 0。
///
/// # 契約
/// - 後: 語を順に並べ、`len` バイトまで 0 で埋めたもの @test(sake::guests fontenum::the_default_host_matches_windows) @test(sake::guests japan::fontfam::the_japanese_host_matches_windows)
fn metric_bytes(font: &[u32; 7], metric: &[u32; 13], rest: &[u32], len: usize) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(len);
    for word in metric.iter().chain([&charset_word(font)]).chain(rest) {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.resize(len, 0);
    bytes
}

impl Family {
    /// 呼び戻しの 1 つ目の引数 (ENUMLOGFONTA の 156 バイト)。
    ///
    /// # 契約
    /// - 後: LOGFONTA の名前の前の 7 語、名前、全体の名前、形の名前 (各々 NUL の後ろは 0) @test(sake::guests japan::fontfam::the_japanese_host_matches_windows)
    #[must_use]
    pub fn enum_log_font(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(156);
        for word in self.font {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        for (text, room) in [self.face, self.full, self.style].into_iter().zip(FAMILY_ROOMS) {
            push_name(&mut bytes, text, room);
        }
        bytes
    }

    /// 呼び戻しの 2 つ目の引数 (NEWTEXTMETRICA の 72 バイト)。
    ///
    /// # 契約
    /// - 後: TEXTMETRICA の 14 語と、TrueType なら NEWTEXTMETRICA の残り、他は 0 @test(sake::guests japan::fontfam::the_japanese_host_matches_windows)
    pub fn metrics(&self) -> Vec<u8> {
        metric_bytes(self.font, self.metric, self.truetype.map(<[u32; 4]>::as_slice).absent(Absent::NotFound, &[]), FAMILY_METRIC_LEN)
    }
}

/// 名前を欄の大きさまで 0 で埋めたバイト列にして足す。
///
/// # 契約
/// - 後: `bytes` の後ろに `text` と、`room` バイトまでの 0 を足す (`text` が `room` 以上なら `room` バイトに切る。表は
///   ビルドで欄に収まると確かめてある) @test(sake::guests fontenum::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Vec<u8>, &[u8], usize))]
fn push_name(bytes: &mut Vec<u8>, text: &[u8], room: usize) {
    bytes.extend(text.iter().copied().chain(core::iter::repeat(0)).take(room));
}

impl Listed {
    /// 呼び戻しの 1 つ目の引数 (ENUMLOGFONTEXA の 188 バイト)。
    ///
    /// # 契約
    /// - 後: LOGFONTA の名前の前の 7 語、名前、全体の名前、形の名前、文字集合の名前 (各々 NUL の後ろは 0) @test(sake::guests fontenum::the_default_host_matches_windows)
    #[must_use]
    pub fn enum_log_font(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(188);
        for word in self.font {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        for (text, room) in [self.face, self.full, self.style, self.script].into_iter().zip(NAME_ROOMS) {
            push_name(&mut bytes, text, room);
        }
        bytes
    }

    /// 呼び戻しの 2 つ目の引数 (NEWTEXTMETRICEXA の 96 バイト)。
    ///
    /// # 契約
    /// - 後: TEXTMETRICA の 14 語と、TrueType なら NEWTEXTMETRICA の残りと FONTSIGNATURE、他は 0 @test(sake::guests fontenum::the_default_host_matches_windows)
    pub fn metrics(&self) -> Vec<u8> {
        metric_bytes(self.font, self.metric, self.truetype.map(<[u32; 10]>::as_slice).absent(Absent::NotFound, &[]), METRIC_LEN)
    }
}

/// ANSI のコードページの Windows で測った書体の表。
///
/// # 契約
/// - 後: 932 なら日本語の Windows の PC で測った表、1252 なら CI の Windows で測った表 @test(sake::guests fontenum::the_default_host_matches_windows) @test(sake::translated translated::the_fontenum_scenario_on_japanese_windows_matches)
#[must_use]
pub fn rows_of(page: CodePage) -> &'static [Listed] {
    match page {
        CodePage::Japanese => &FONT_ROWS_932,
        CodePage::Western => &FONT_ROWS,
    }
}

/// 測った列挙の書体の番号の列 (渡す順)。
///
/// # 契約
/// - 拒む: 測っていない文字集合と名前の組なら `None`
/// - 後: そのコードページの表で、文字集合が同じで、名前が大文字と小文字 (ASCII) を除いて同じ列挙の番号の列 @test(sake::guests fontenum::the_default_host_matches_windows)
#[must_use]
pub fn measured(page: CodePage, charset: u8, face: &[u8]) -> Option<&'static [u16]> {
    let lists = match page {
        CodePage::Japanese => &FONT_LISTS_932,
        CodePage::Western => &FONT_LISTS,
    };
    for (known_charset, known_face, rows) in lists {
        if *known_charset == charset && name_matches(Some(known_face.as_bytes()), Some(face)) {
            return Some(rows);
        }
    }
    None
}

/// 932 の測った列挙に名前 `want` (LCMAP_UPPERCASE の写しの UTF-16) の書体が有るか。
///
/// # 契約
/// - 後: `FONT_ROWS_932` の書体の名前のどれかの写しと同じなら真 @test(names_on_the_japanese_machine_keep_their_own_face)
#[must_use]
pub(crate) fn lists(want: &[u16]) -> bool {
    FONT_ROWS_932.iter().any(|row| wide(row.face, CodePage::Japanese).is_some_and(|units| units.into_iter().map(upper).eq(want.iter().copied())))
}

/// 測った列挙の名前 `known` と、渡された名前 `asked` が同じか (`None` は NULL)。
///
/// # 契約
/// - 後: 両方 NULL か、両方あって ASCII の大文字と小文字を除いて同じなら真 (Windows 実機 guest/fontenum.golden の upper、guest/fontfam.ja-golden の upper) @kani(gdi_font_name_matches)
#[must_use]
pub const fn name_matches(known: Option<&[u8]>, asked: Option<&[u8]>) -> bool {
    match (known, asked) {
        (None, None) => true,
        (Some(known), Some(asked)) => known.eq_ignore_ascii_case(asked),
        (None, Some(_)) | (Some(_), None) => false,
    }
}

#[cfg(test)]
mod tests;
#[cfg(kani)]
mod proofs;
