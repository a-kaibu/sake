//! コードページの変換 (kernel32 の `MultiByteToWideChar`・`WideCharToMultiByte`・`IsDBCSLeadByteEx`・
//! `GetCPInfo`)。
//!
//! 変換するのはコードページ 932・1252・65001 で、表と関数の約束は Windows 実機の出力 (guest/cp932.golden・
//! guest/western.golden・guest/utf8conv.golden) から決めた。他のコードページは、実機で有無と `CPINFO` を測ったものだけを `GetCPInfo` が答え、
//! 無いと測ったものは ERROR_INVALID_PARAMETER にする。CP_ACP と CP_THREAD_ACP は実行の設定の既定の
//! ANSI コードページ ([`CodePage`]、`GetACP` の値) を指す。CP_OEMCP と CP_MACCP は扱わない。
//!
//! 引数の誤りの順 (実機): コードページ・NULL の列・長さ 0・負の出力の長さ・NULL の出力先は
//! どれも ERROR_INVALID_PARAMETER で、フラグの誤り (ERROR_INVALID_FLAGS) より先に調べる。
//! 変換は一文字ずつ進み、出力先へ書きながら、変換できない列 (MB_ERR_INVALID_CHARS) や入れ物の
//! 不足に出会ったところで止まる (それまでに書いた文字は残る)。


use sake_save::Save;

use self::cp932::Invalid;
pub use self::western::{western, western_fit, western_unit};
use crate::cases::Kernel32Case;

pub mod calls;
pub mod cp932;
pub mod oem437;
pub mod utf8;
pub mod valid;
pub mod western;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 932 の先頭のバイトかどうか (`IsDBCSLeadByteEx`)。先頭のバイトは続いた二つの範囲なので、表を引かずに比べる
/// (範囲が表と同じことは、この crate の build.rs が全てのバイトについてコンパイルのときに確かめさせる)。
///
/// # 契約
/// - 後: 実機の IsDBCSLeadByteEx(932, byte) と同じ @test(sake::guests cp932::the_default_host_matches_windows)
#[must_use]
pub const fn is_lead(byte: u8) -> bool {
    matches!(byte, 0x81..=0x9F | 0xE0..=0xFC)
}

/// UTF-16 の一文字を 932 にした結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoded {
    /// 1 バイト。
    One(u8),
    /// 2 バイト。
    Two(u8, u8),
    /// 変換できず、既定の文字に置き換える。
    Default,
}

/// ゲストから見える既定の ANSI コードページ (機械の地域の設定)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum CodePage {
    /// 932 (日本語、Shift_JIS)。日本語の作品のため既定にする。
    #[default]
    Japanese,
    /// 1252 (西欧。CI の Windows 実機と同じ)。
    Western,
}

impl CodePage {
    /// コードページの番号。
    ///
    /// # 契約
    /// - 後: 932 か 1252 @test(sake::guests acp::the_default_host_matches_windows)
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            CodePage::Japanese => 932,
            CodePage::Western => 1252,
        }
    }

    /// 同じ地域の設定の OEM コードページの番号 (コンソールの始めのコードページ)。
    ///
    /// # 契約
    /// - 後: 932 なら 932、1252 なら 437 @test(sake::guests concode::the_default_host_matches_windows)
    #[must_use]
    pub const fn oem(self) -> u32 {
        match self {
            CodePage::Japanese => 932,
            CodePage::Western => 437,
        }
    }

    /// 記録の形の名前 (番号の十進)。
    ///
    /// # 契約
    /// - 後: 記録の形の名前 (`from_name` で戻る) @test(any_recorded_run_replays_the_same)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            CodePage::Japanese => "932",
            CodePage::Western => "1252",
        }
    }

    /// 記録の形の名前から。
    ///
    /// # 契約
    /// - 拒む: 知らない名前なら `None`
    /// - 後: その名前のコードページ (`name` の逆) @test(any_recorded_run_replays_the_same)
    #[must_use]
    pub fn from_name(name: &str) -> Option<CodePage> {
        [CodePage::Japanese, CodePage::Western].into_iter().find(|page| page.name() == name)
    }
}

/// 変換するコードページ。
const CP932: u32 = 932;
/// 既定の OEM コードページの名前 (CP_OEMCP)。
const OEM_PAGE: u32 = 1;
/// 扱わない既定のコードページの名前 (CP_MACCP)。
const MAC_PAGE: u32 = 2;
/// コードページの番号が指すもの。
pub enum Page {
    /// 932 (変換する)。
    Cp932,
    /// 実機にあると測った他のコードページ (`GetCPInfo` だけが答える)。
    Measured(&'static PageInfo),
    /// 実機に無いと測った番号。
    Missing,
}

/// `CPINFO` の中身。
#[derive(Debug, PartialEq, Eq)]
pub struct PageInfo {
    /// MaxCharSize。
    pub max_char_size: u32,
    /// DefaultChar。
    pub default_char: [u8; 2],
    /// LeadByte。
    pub lead_byte: [u8; 12],
}

include!(concat!(env!("OUT_DIR"), "/pages_table.rs"));

/// `code_page` の指す番号 (`run` は実行の設定のコードページ)。CP_ACP と CP_THREAD_ACP は ANSI、CP_OEMCP は OEM の番号。
#[must_use]
pub const fn resolved(code_page: u32, run: CodePage) -> u32 {
    match code_page {
        0 | 3 => run.number(),
        OEM_PAGE => run.oem(),
        _ => code_page,
    }
}

/// `code_page` を引く ([`resolved`])。CP_MACCP と、測っていない番号は扱わない。
///
/// # 契約
/// - 拒む: CP_MACCP と、実機で測っていない番号は、その使い方
/// - 後: 932、測った他のコードページの CPINFO、無いと測った番号のどれか @test(sake::guests cp932::the_default_host_matches_windows)
pub fn page(code_page: u32, run: CodePage) -> Result<Page, Kernel32Case> {
    let code_page = resolved(code_page, run);
    if code_page == CP932 {
        return Ok(Page::Cp932);
    }
    if code_page == MAC_PAGE {
        return Err(Kernel32Case::MacCodePage);
    }
    match PAGES.iter().find(|(number, _)| *number == code_page) {
        Some((_, Some(info))) => Ok(Page::Measured(info)),
        Some((_, None)) => Ok(Page::Missing),
        None => Err(Kernel32Case::UnmeasuredCodePage),
    }
}

/// UTF-16 の列を、コードページ `page` で、`capacity` バイト (`None` なら大きさを問う) の入れ物へ一文字ずつ変換する。
/// 返す真偽は、入れ物へ書いた (大きさを問うなら数えた) 文字に既定の文字があったか (実機は、足りずに
/// 書かなかった文字を数えない)。サロゲートは組でも一つずつ変換する。
///
/// # 契約
/// - 後: 書いた (大きさを問うなら数えた) バイト、足りずに止まったか、書いた文字に既定の文字があったか @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests western::the_default_host_matches_windows)
#[must_use]
pub fn encode_into(units: &[u16], page: CodePage, best_fit: bool, default: u8, capacity: Option<usize>) -> Filled {
    let mut filled = Filled { bytes: sake_winapi::guest::Short::new(), short: false, used: false };
    for unit in units {
        let encoded = match page {
            CodePage::Western => western::encode(*unit, best_fit),
            CodePage::Japanese => cp932::encode(*unit, best_fit),
        };
        let (first, second) = match encoded {
            Encoded::One(byte) => (byte, None),
            Encoded::Two(lead, trail) => (lead, Some(trail)),
            Encoded::Default => (default, None),
        };
        let len = if second.is_some() { 2 } else { 1 };
        if capacity.is_some_and(|room| filled.bytes.len().saturating_add(len) > room) {
            filled.short = true;
            return filled;
        }
        filled.used |= encoded == Encoded::Default;
        filled.bytes.push(first);
        if let Some(trail) = second {
            filled.bytes.push(trail);
        }
    }
    filled
}

/// `encode_into` の結果。
#[derive(Debug, PartialEq, Eq)]
pub struct Filled {
    /// 書いた (大きさを問うなら数えた) バイト。
    pub bytes: sake_winapi::guest::Short<u8>,
    /// 入れ物が足りずに止まった。
    pub short: bool,
    /// 既定の文字を使った。
    pub used: bool,
}

/// 出力の長さの引数 (0 は大きさを問う)。負の長さは呼ぶ側で誤りにしてある。
///
/// # 契約
/// - 拒む: usize に入らない長さは、その使い方
/// - 後: 0 なら `None`、他はその数 @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests utf8conv::the_default_host_matches_windows)
pub fn room(value: u32) -> Result<Option<usize>, Kernel32Case> {
    if value == 0 {
        return Ok(None);
    }
    usize::try_from(value).map(Some).map_err(|_| Kernel32Case::ConversionOver4GiB)
}

/// SHIFTJIS_CHARSET のフォントで描くか測るバイト列を UTF-16 にする (文字が無い列は MultiByteToWideChar の置き換えの文字)。
///
/// # 契約
/// - 拒む: なし (置き換える変換は全ての列に文字を返す)。変換が失敗したと答えれば `None`
/// - 後: 932 の旗の無い MultiByteToWideChar と同じ文字 (文字の無い組は U+30FB) @test(sake::guests strikes::the_default_host_matches_windows)
#[must_use]
pub fn drawn_japanese(bytes: &[u8]) -> Option<Vec<u16>> {
    cp932::decode(bytes, Invalid::Replace).ok()
}

/// 既定の ANSI コードページ `code_page` のバイトの列を UTF-16 にする ([`ansi`] の逆)。
///
/// # 契約
/// - 拒む: 932 で変換できない列があれば `None`
/// - 後: 932 は MultiByteToWideChar(932, MB_ERR_INVALID_CHARS) と同じ単位、1252 は表の文字 @test(sake::guests process::the_default_host_matches_windows)
#[must_use]
pub fn wide(bytes: &[u8], code_page: CodePage) -> Option<Vec<u16>> {
    widen(bytes, code_page, Invalid::Fail)
}

/// 既定の ANSI コードページ `code_page` のバイトの列を、変換できない列の扱い `invalid` で UTF-16 にする。
///
/// # 契約
/// - 拒む: `invalid` が `Fail` で 932 で変換できない列があれば `None`
/// - 後: 932 は MultiByteToWideChar(932) と同じ単位 (`Replace` なら変換できない組は置き換える)、1252 は表の文字 @test(sake::guests findwin::the_default_host_matches_windows) @test(sake::guests process::the_default_host_matches_windows)
#[must_use]
pub fn widen(bytes: &[u8], code_page: CodePage, invalid: Invalid) -> Option<Vec<u16>> {
    match code_page {
        CodePage::Western => Some(bytes.iter().map(|byte| western_unit(*byte)).collect()),
        CodePage::Japanese => cp932::decode(bytes, invalid).ok(),
    }
}

/// UTF-16 の文字列を既定の ANSI コードページ `code_page` のバイトにする。
///
/// # 契約
/// - 拒む: 1252 の表に無い、仮名でも漢字 (U+4E00 から U+9FFF) でもない文字があれば `None` (932 は拒まない)
/// - 後: 932 は WideCharToMultiByte(932, 0) と同じバイト (最も近い文字にもできなければ既定の文字 `?`。日本語版 Windows 実機の guest/loadstr.ja-golden)、1252 は表のそのままの対応で、仮名と漢字は既定の文字 `?` (guest/dxmenuja.golden の text) @test(sake::guests loadstr::the_default_host_matches_windows) @test(sake::guests dxmenuja::the_default_host_matches_windows) @test(sake::guests exename::the_default_host_matches_windows) @test(sake::guests japan::loadstr::the_japanese_host_matches_windows)
#[must_use]
pub fn ansi(units: &[u16], code_page: CodePage) -> Option<Vec<u8>> {
    match code_page {
        CodePage::Western => units.iter().map(|unit| western(*unit).or(matches!(unit, 0x3040..=0x30FF | 0x4E00..=0x9FFF).then_some(b'?'))).collect(),
        CodePage::Japanese => Some(cp932_bytes(units)),
    }
}

/// UTF-16 の文字列を 932 のバイトにする。
///
/// # 契約
/// - 後: WideCharToMultiByte(932, 0) と同じバイト (最も近い文字にもできなければ既定の文字 `?`) @test(sake::guests japan::loadstr::the_japanese_host_matches_windows)
#[must_use]
pub fn cp932_bytes(units: &[u16]) -> Vec<u8> {
    let [default, _] = CP932_INFO.default_char;
    encode_into(units, CodePage::Japanese, true, default, None).bytes.into_vec()
}

/// 932 の ANSI の性質: どの文字も一バイトか二バイトになり (変換できなければ既定の文字 `?`)、ASCII はそのまま。
///
/// # 契約
/// - 後: 性質が成り立たなければ panic する @test(every_unit_has_japanese_ansi_bytes)
#[cfg(any(test, kani))]
pub(crate) fn japanese_ansi_holds(unit: u16) {
    let bytes = ansi(&[unit], CodePage::Japanese);
    assert!(bytes.as_ref().is_some_and(|bytes| (1..=2).contains(&bytes.len())));
    if let Ok(ascii) = u8::try_from(unit) && ascii.is_ascii() {
        assert_eq!(bytes, Some(vec![ascii]));
    }
}
