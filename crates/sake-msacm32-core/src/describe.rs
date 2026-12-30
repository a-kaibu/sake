//! 駆動部と形式の種類の説明のバイトと、その文字の直し方。

use sake_kernel32_core::codepage::{CodePage, ansi, wide};
use sake_num::{Absent, OrAbsent as _, host_len};
use sake_save::Save;

pub mod driver;
pub mod tag;
#[cfg(test)]
mod tests;

/// 構造体の文字列の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Text {
    /// 既定の ANSI のコードページ。
    Ansi,
    /// UTF-16。
    Wide,
}

/// 構造体の語のバイト数と、後ろに並ぶ欄の文字の数。
#[derive(Clone, Copy, Debug)]
pub struct Fields<'a> {
    /// 初めの語のバイト数。
    pub words: usize,
    /// 欄の文字の数。
    pub rooms: &'a [u32],
}

/// 駆動部の表の文字列 `bytes` (1252) を、`room` 文字の欄のバイトにする。
///
/// # 契約
/// - 拒む: 既定のコードページに直せなければ `None`
/// - 後: 後ろを 0 で埋めた欄 @test(prop_the_texts_fill_their_rooms) @test(sake::guests acmadmin::the_default_host_matches_windows)
#[must_use]
pub fn text(code_page: CodePage, bytes: &[u8], text: Text, room: usize) -> Option<Vec<u8>> {
    let mut units = wide(bytes, CodePage::Western)?;
    match text {
        Text::Ansi => {
            let mut bytes = ansi(&units, code_page)?;
            bytes.resize(room, 0);
            Some(bytes)
        }
        Text::Wide => {
            units.resize(room, 0);
            Some(units.into_iter().flat_map(u16::to_le_bytes).collect())
        }
    }
}

/// UTF-16 の構造体 `block` の、初めの `words` バイトの後ろに並ぶ `rooms` 文字ずつの欄を、既定の ANSI のコードページにする。
///
/// # 契約
/// - 拒む: 直せない文字列か、直すと欄に入らない文字列なら `None`
/// - 後: 初めの語はそのまま。文字の欄は初めの 0 までを直し、後ろは 0 @test(prop_the_texts_fill_their_rooms) @test(sake::guests acmuser::the_default_host_matches_windows)
#[must_use]
pub fn narrowed(code_page: CodePage, block: &[u8], Fields { words, rooms }: Fields<'_>) -> Option<Vec<u8>> {
    let mut bytes = block.get(..words)?.to_vec();
    let mut units = block.get(words..)?.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair));
    for room in rooms {
        let room = host_len(*room);
        let mut text = Vec::new();
        for _ in 0..room {
            text.push(units.next()?);
        }
        let end = text.iter().position(|unit| *unit == 0).absent(Absent::NotFound, room);
        text.truncate(end);
        let mut narrow = ansi(&text, code_page)?;
        if narrow.len() > room {
            return None;
        }
        narrow.resize(room, 0);
        bytes.extend(narrow);
    }
    Some(bytes)
}
