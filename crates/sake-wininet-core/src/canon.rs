//! `InternetCanonicalizeUrl` の書き換え (純な関数)。
//!
//! Windows 実機で測った規則 (guest/canonurl.golden) をそのまま書く。URL はバイトの並びで受ける。
//! 空白・制御の字の切り落とし、`\` を `/` にする所、`.` と `..` の畳み方、`%XX` にする字は、スキームの種類 (下の一覧) と
//! 旗で決まる。

mod absolute;
pub mod api;
mod files;
mod relative;
#[cfg(test)]
mod tests;
mod text;

use text::{Style, is_blank, leading_drive, scheme_of, trim_end_by, trim_start_by};

/// 旗のビットで、この書き換えが意味を知るもの。
pub const KNOWN_FLAGS: u32 = NO_ENCODE | NO_META | ENCODE_SPACES_ONLY | BROWSER_MODE | ENCODE_PERCENT | ICU_ESCAPE;
/// ICU_NO_ENCODE。
const NO_ENCODE: u32 = 0x2000_0000;
/// ICU_NO_META。
const NO_META: u32 = 0x0800_0000;
/// ICU_ENCODE_SPACES_ONLY。
const ENCODE_SPACES_ONLY: u32 = 0x0400_0000;
/// ICU_BROWSER_MODE (この関数の答えは変わらない)。
const BROWSER_MODE: u32 = 0x0200_0000;
/// ICU_ENCODE_PERCENT。
const ENCODE_PERCENT: u32 = 0x1000;
/// ICU_ESCAPE (ICU_DECODE が無ければ答えは変わらない)。
const ICU_ESCAPE: u32 = 0x8000_0000;

/// `dots` と末尾の扱いを分けるスキーム。`\` を `/` にする。
const CONVERT: [&[u8]; 7] = [b"http", b"https", b"news", b"nntp", b"snews", b"gopher", b"telnet"];
/// 階層のある形として扱うスキーム ([`CONVERT`] を含む)。
const SPECIAL: [&[u8]; 6] = [b"ftp", b"res", b"wais", b"local", b"mk", b"search-ms"];
/// 中身をそのまま持つスキーム。
const OPAQUE: [&[u8]; 5] = [b"mailto", b"javascript", b"vbscript", b"about", b"shell"];

/// スキーム名の種類。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Family {
    /// [`CONVERT`] の名前。
    Convert,
    /// [`SPECIAL`] の名前。
    Special,
    /// [`OPAQUE`] の名前。
    Opaque,
    /// `file`。
    File,
    /// 上のどれでもない名前。
    Other,
}

impl Family {
    /// 小文字のスキーム名の種類。
    fn of(name: &[u8]) -> Self {
        match name {
            b"file" => Self::File,
            _ if CONVERT.contains(&name) => Self::Convert,
            _ if SPECIAL.contains(&name) => Self::Special,
            _ if OPAQUE.contains(&name) => Self::Opaque,
            _ => Self::Other,
        }
    }

    /// 階層のある形として扱うか。
    const fn hierarchical(self) -> bool {
        matches!(self, Self::Convert | Self::Special)
    }
}

/// `url` を `flags` で書き換える。`flags` は [`KNOWN_FLAGS`] の中のビット。
///
/// # 契約
/// - 後: guest/canonurl.golden の通り @test(sake::guests canonurl::the_default_host_matches_windows)
#[must_use]
pub fn canonicalize(url: &[u8], flags: u32) -> Vec<u8> {
    let style = Style::of(flags);
    let answer = dispatch(url, style);
    let opaque = scheme_of(&answer).is_some_and(|(name, _)| OPAQUE.contains(&name));
    if opaque || trim_start_by(url, is_blank).starts_with(b"#") { answer } else { trim_end_by(&answer, is_blank).to_vec() }
}

/// 形ごとの書き換え。
fn dispatch(url: &[u8], style: Style) -> Vec<u8> {
    if leading_drive(url) {
        return files::drive(&text::without_controls(trim_end_by(url, is_blank)), style);
    }
    if url.starts_with(b"\\\\") {
        return files::share(&text::without_controls(trim_end_by(url, is_blank)), style);
    }
    let mut cleaned = trim_end_by(trim_start_by(url, is_blank), |byte| byte < b' ');
    let head = scheme_of(cleaned).map(|(name, _)| name.to_ascii_lowercase());
    let family = head.as_deref().map(Family::of);
    let mut trail = false;
    match family {
        None | Some(Family::Convert | Family::Special) => {
            let special = family.is_some();
            trail = special && cleaned.ends_with(b" ") && trim_end_by(cleaned, |byte| byte == b' ').ends_with(b".");
            if special || !cleaned.starts_with(b"#") {
                cleaned = trim_end_by(cleaned, |byte| byte == b' ');
            }
        }
        Some(Family::Opaque | Family::File | Family::Other) => {
            let cut = trim_end_by(cleaned, is_blank);
            if !(family == Some(Family::Opaque) && (cut.ends_with(b"?") || cut.ends_with(b"#"))) {
                cleaned = cut;
            }
        }
    }
    let cleaned = text::without_controls(cleaned);
    match scheme_of(&cleaned) {
        Some((name, rest)) => absolute::rewrite(&name.to_ascii_lowercase(), rest, style, trail),
        None => relative::rewrite(&cleaned, trim_start_by(url, is_blank), style),
    }
}
