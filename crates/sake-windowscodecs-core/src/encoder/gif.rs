//! GIF の書き出し。ファイルの中身は [`sake_image::gif_write`]。
//!
//! 全て Windows 実機 (guest/wicencgif.golden) で測った。
//! - 画素の形式は、何を頼んでも 8 ビットの索引。
//! - 色の表は、エンコーダーの SetPalette がファイル全体の、絵の SetPalette がその絵のもの。どちらも無ければ行を書けない。
//! - 色を決めない絵は、色を決めた前の絵の局所の表をそのまま書き、符号は 256 色の長さにする。透過色も、透過色を持つ表が
//!   次に現れるまで引き継ぐ。
//! - 画面の大きさは、エンコーダーの Commit で、絵の辺ごとの一番大きい長さに書き直す (流れの先頭から 6 バイト目)。
//! - 最初の行を書くときに絵の前の部分 (ファイルの最初なら見出しも) を書き、画素は絵の Commit で、終わりの印はエンコーダーの
//!   Commit で書く。
//! - 絵は、前の絵を Commit した後ならいくつでも作れる。エンコーダーを Commit した後も同じ。

use sake_image::Size;
use sake_image::gif_write::{self, Table};
use sake_save::Save;

use crate::refusal::Refusal;

use super::{Coder, Draft};

#[cfg(test)]
mod tests;

/// 流れの先頭から、画面の大きさの欄までのバイト数。
pub const SCREEN_AT: u64 = 6;

/// ファイル全体の状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Book {
    /// エンコーダーの SetPalette の色。
    global: Vec<u32>,
    /// 見出しを書いたか。
    headed: bool,
    /// これまでの絵の、辺ごとの一番大きい長さ。
    screen: Option<Size>,
    /// 色を決めた最後の絵が局所に書いた表の色。書かなければ空。
    local: Vec<u32>,
    /// 最後に決まった透過色の番号。
    transparent: Option<u8>,
}

impl Book {
    /// エンコーダーの SetPalette。透過色を持てば、以後の透過色になる。
    ///
    /// # 契約
    /// - 後: 色を覚え、透過色が無ければ前の透過色を残す @test(a_transparent_colour_stays_until_another)
    pub fn palette(&mut self, colors: Vec<u32>) {
        self.transparent = Table::new(&colors).and_then(Table::transparent).or(self.transparent);
        self.global = colors;
    }

    /// ファイルに絵があるか。
    ///
    /// # 契約
    /// - 後: 見出しを書いた後は真 @test(the_header_is_written_once)
    #[must_use]
    pub const fn headed(&self) -> bool {
        self.headed
    }

    /// 全体の色の表の色。
    #[must_use]
    pub fn global(&self) -> &[u32] {
        &self.global
    }

    /// 見出しを書き直す、画面の大きさの欄。絵が無ければ `None`。
    ///
    /// # 契約
    /// - 後: 絵の辺ごとの一番大きい長さ @test(the_header_is_written_once)
    #[must_use]
    pub fn screen(&self) -> Option<[u8; 4]> {
        gif_write::screen(self.screen?)
    }

    /// `size` の絵を書き始め、画素の前に書くバイトを返す。`colors` は絵の表の色。
    fn begin(&mut self, size: Size, colors: &[u32]) -> Result<Vec<u8>, Refusal> {
        let global = Table::new(&self.global);
        let palette = Table::new(colors);
        if palette.is_none() && global.is_none() {
            return Err(Refusal::PaletteUnavailable);
        }
        let header = if self.headed { Some(Vec::new()) } else { gif_write::header(size, global) };
        let mut out = header.ok_or(Refusal::ImageSizeOutOfRange)?;
        // 色を決めない絵は、前の絵の局所の表と透過色を使う。
        if let Some(palette) = palette {
            self.local = if palette.differs(global) { colors.to_vec() } else { Vec::new() };
            self.transparent = palette.transparent().or(self.transparent);
        }
        out.extend(gif_write::image(size, palette, Table::new(&self.local), self.transparent).ok_or(Refusal::ImageSizeOutOfRange)?);
        self.headed = true;
        let screen = match self.screen {
            Some(screen) => Size { width: screen.width.max(size.width), height: screen.height.max(size.height) },
            None => size,
        };
        self.screen = Some(screen);
        Ok(out)
    }
}

/// 行を集めている途中の絵。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Picture {
    /// 絵の表の色。
    palette: Vec<u32>,
    /// 色の番号 (上の行から)。
    indices: Vec<u8>,
}

impl Picture {
    /// 圧縮した画素。
    ///
    /// # 契約
    /// - 後: 絵の表のビット数で圧縮した番号 @test(the_header_is_written_once)
    #[must_use]
    pub fn finish(self) -> Option<Vec<u8>> {
        gif_write::data(&self.indices, Table::new(&self.palette))
    }
}

/// `draft` の絵に行 `rows` を足す。最初の行なら、画素の前に書くバイトを返す。
///
/// # 契約
/// - 拒む: 大きさの無い絵は NOTINITIALIZED、表の無い絵は PALETTEUNAVAILABLE
/// - 後: 見出しはファイルに一度だけ、絵の前の部分は絵に一度だけ @test(the_header_is_written_once)
pub(super) fn fed(draft: &mut Draft, book: &mut Book, rows: &[u8]) -> Result<Vec<u8>, Refusal> {
    if let Some(Coder::Gif(picture)) = &mut draft.writer {
        picture.indices.extend_from_slice(rows);
        return Ok(Vec::new());
    }
    let size = draft.size.ok_or(Refusal::NotInitialized)?;
    let out = book.begin(size, &draft.colors)?;
    draft.writer = Some(Coder::Gif(Box::new(Picture { palette: draft.colors.clone(), indices: rows.to_vec() })));
    Ok(out)
}
