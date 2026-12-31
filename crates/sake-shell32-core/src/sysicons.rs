//! システムのイメージ一覧を使う `SHGetFileInfoW` の判断。Windows の実機で測った決まり (guest/sysicons.golden):
//! - 答えは一覧のハンドル (大きい一覧は 32 画素、小さい一覧は 16 画素で、同じ大きさには同じハンドル)。SHFILEINFOW には
//!   hIcon 0・番号・属性 0 と、表示の名前と種類の名前の先頭の 0 だけを書く。
//! - 名前の番号は拡張子 (大文字と小文字を区別しない) ごとで、ディレクトリの属性があれば名前を見ない。
//! - 最後のエラーは、名前を問うと 0、ITEMIDLIST を問うと変えない。文書のフォルダーを初めて問うと 0x12A。

pub mod call;
#[cfg(test)]
mod tests;

use sake_winapi::word::Word;
use sake_comctl32_core::sysart::Art;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::guest::Va;

use crate::itemlist::Kind;

/// SHGFI_SMALLICON。
const SMALL_ICON: u32 = 0x1;
/// SHGFI_USEFILEATTRIBUTES。
const USE_ATTRIBUTES: u32 = 0x10;
/// SHGFI_PIDL。
const BY_ITEMS: u32 = 0x8;
/// SHGFI_SYSICONINDEX。
const SYSTEM_INDEX: u32 = 0x4000;
/// FILE_ATTRIBUTE_DIRECTORY。
const DIRECTORY: u32 = 0x10;

/// 答えた後に書く最後のエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    /// ERROR_SUCCESS。
    Success,
    /// ERROR_TOO_MANY_POSTS。
    TooManyPosts,
}

/// 何を問うか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    /// 名前を見ず、一覧だけ。
    List,
    /// ITEMIDLIST。
    Items,
    /// 名前と属性。
    Name,
}

/// 一覧の番号を問う呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    /// 何を問うか。
    pub subject: Subject,
    /// 一覧の絵の一辺の画素の数。
    pub side: u32,
}

/// 旗 `flags` の呼び出し。一覧の番号を問わない旗と測っていない旗の組は `None`。
#[must_use]
pub const fn request(flags: u32) -> Option<Request> {
    let side = if flags & SMALL_ICON == 0 { 32 } else { 16 };
    let subject = match flags & !SMALL_ICON {
        SYSTEM_INDEX => Subject::List,
        rest if rest == SYSTEM_INDEX | BY_ITEMS => Subject::Items,
        rest if rest == SYSTEM_INDEX | USE_ATTRIBUTES => Subject::Name,
        _ => return None,
    };
    Some(Request { subject, side })
}

/// 同じ絵の拡張子の組。組の外の拡張子は種類の分からないファイル。
const GROUPS: [(Art, &[&str]); 12] = [
    (Art::Text, &["txt", "log"]),
    (Art::Settings, &["ini", "inf"]),
    (Art::Library, &["dll", "sys"]),
    (Art::Application, &["exe", "com"]),
    (Art::Batch, &["bat", "cmd"]),
    (Art::Help, &["chm"]),
    (Art::Image, &["bmp", "png", "jpg", "gif"]),
    (Art::Archive, &["zip", "7z"]),
    (Art::Cabinet, &["cab"]),
    (Art::Web, &["xml", "htm", "html"]),
    (Art::Installer, &["msi"]),
    (Art::Font, &["ttf"]),
];

/// 名前 `name` (UTF-16) と属性 `attributes` の絵。
#[must_use]
pub fn art_of_name(name: &[u16], attributes: u32) -> Art {
    if attributes & DIRECTORY != 0 {
        return Art::Folder;
    }
    let Some(last) = name.rsplit(|&unit| unit == u16::from(b'\\')).next() else { return Art::File };
    let mut parts = last.rsplitn(2, |&unit| unit == u16::from(b'.'));
    let (Some(extension), Some(_)) = (parts.next(), parts.next()) else { return Art::File };
    let same = |known: &str| extension.len() == known.len() && extension.iter().zip(known.bytes()).all(|(&unit, byte)| u8::try_from(unit).is_ok_and(|unit| unit.eq_ignore_ascii_case(&byte)));
    GROUPS.iter().find(|(_, known)| known.iter().any(|known| same(known))).map(|(art, _)| *art).absent(Absent::NotFound, Art::File)
}

/// 項目の種類の並び `kinds` の絵。項目の無いもの (デスクトップ) と仮想のフォルダーは測っていないので `None`。
#[must_use]
pub const fn art_of_items(kinds: &[Kind]) -> Option<Art> {
    if matches!(kinds.first(), Some(Kind::Virtual)) {
        return None;
    }
    if kinds.len() > 1 {
        return Some(Art::Folder);
    }
    Some(match kinds.first() {
        None | Some(Kind::Virtual) => return None,
        Some(Kind::Computer) => Art::Computer,
        Some(Kind::Network) => Art::Network,
        Some(Kind::Whole) => Art::Documents,
        Some(Kind::Drive | Kind::Name) => Art::Folder,
    })
}

/// 答えた後の最後のエラー。`None` は変えない。`documents` は文書のフォルダーを問うたことがあるかで、初めてならそれを覚える。
pub fn error_after(subject: Subject, art: Art, documents: &mut bool) -> Option<After> {
    match subject {
        Subject::List | Subject::Name => Some(After::Success),
        Subject::Items if art == Art::Documents && !std::mem::replace(documents, true) => Some(After::TooManyPosts),
        Subject::Items => None,
    }
}

/// 番地 `info` の SHFILEINFOW への、番号 `index` の答えの書き込み (書く順)。
#[must_use]
pub fn writes(info: Va, index: u32, word: Word) -> [(Va, Vec<u8>); 3] {
    let icon: u32 = match word {
        Word::Narrow => 4,
        Word::Wide => 8,
    };
    let mut head = vec![0; sake_num::host_len(icon)];
    head.extend_from_slice(&index.to_le_bytes());
    head.extend_from_slice(&[0; 4]);
    let display = info.wrapping_add(icon).wrapping_add(8);
    [(info, head), (display, vec![0; 2]), (display.wrapping_add(520), vec![0; 2])]
}
