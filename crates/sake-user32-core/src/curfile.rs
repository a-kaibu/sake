//! ファイルのカーソル (user32 の `LoadCursorFromFile`) の、ファイルの中身から作るカーソルの形。Windows 実機との照合は
//! guest/curfile.golden。

#[cfg(test)]
mod tests;

use sake_gdi32_core::surface::Depth;
use sake_geom::Point;

use crate::cases::User32Case;
use crate::cursors::Cursor;
use crate::iconload::dib_shape;
use crate::le::{dword, word};
use crate::masks::Span;

/// .ico のファイルの種類 (ICONDIR の idType)。
const ICON_TYPE: u16 = 1;
/// .cur のファイルの種類 (ICONDIR の idType)。
const CURSOR_TYPE: u16 = 2;
/// 動くカーソル (.ani) のファイルの初めの 4 バイト。
const ANIMATED: &[u8] = b"RIFF";
/// アイコンの熱点 (32x32 の像の中央)。項目の熱点の欄は、アイコンでは面の数と画素のビットの数になる。
const ICON_HOT: (u16, u16) = (16, 16);
/// ICONDIR と一つの ICONDIRENTRY の大きさ。
const HEADERS: usize = 22;

/// .cur か .ico のファイルの中身の、一つだけの像の形。
///
/// # Errors
/// 扱わない使い方。
///
/// # 契約
/// - 拒む: 動くカーソル、測っていない種類、一つでない像、[`dib_shape`] の拒む像なら扱わない使い方
/// - 後: 見出しか、項目の言う像の範囲に足りない中身と、初めの語が 0 でない中身は `None` (guest/curfile.golden の four・no_image・one_short・not_cursor)。
///   他は項目の熱点 (アイコンなら [`ICON_HOT`]) と、項目の位置と大きさの DIB の形 @test(sixteen_color_cursor_files_keep_their_pixels) @test(any_file_is_read_or_refused) @test(sake::guests curfile::the_default_host_matches_windows)
pub fn parse(file: &[u8]) -> Result<Option<Cursor>, User32Case> {
    if file.starts_with(ANIMATED) {
        return Err(User32Case::AnimatedCursorFile);
    }
    if file.len() < HEADERS || word(file, 0) != 0 {
        return Ok(None);
    }
    let hot = match word(file, 2) {
        CURSOR_TYPE => (word(file, 10), word(file, 12)),
        ICON_TYPE => ICON_HOT,
        _ => return Err(User32Case::AnimatedCursorFile),
    };
    if word(file, 4) != 1 {
        return Err(User32Case::CursorSetMultiImage);
    }
    match file.get(Span { start: dword(file, 18), len: dword(file, 14) }.range()) {
        Some(dib) => {
            let colored = if word(dib, 14) == Depth::Indexed8.bits() { Depth::Indexed8 } else { Depth::Indexed4 };
            dib_shape(Point { x: hot.0, y: hot.1 }, dib, colored).map(Some)
        }
        None => Ok(None),
    }
}
