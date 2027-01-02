//! 作っている途中の絵と、その段階。

use sake_image::Size;
use sake_image::jpeg_write::Custom;
use sake_image::{jpeg_write, png_write};
use sake_save::Save;

use crate::refusal::Refusal;

use super::Chosen;
use super::asking::Notice;
use super::gif;
use super::bmp::Heading;
use super::options::Settings;
use super::sourcing::Grays;

/// 行を受け取りながらファイルにする書き手。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Coder {
    /// PNG の書き手。
    Png(Box<png_write::Writer>),
    /// JPEG の書き手。
    Jpeg(Box<jpeg_write::Writer>),
    /// GIF の行を集めている絵。
    Gif(Box<gif::Picture>),
}

impl Coder {
    /// 残りのバイト。行が足りなければ `None`。
    ///
    /// # 契約
    /// - 後: 書き手の残りのファイル @test(sake::guests wicencpng::the_default_host_matches_windows) @test(sake::guests wicencjpg::the_default_host_matches_windows)
    #[must_use]
    pub fn finish(self) -> Option<Vec<u8>> {
        match self {
            Coder::Png(writer) => writer.finish(),
            Coder::Jpeg(writer) => writer.finish().ok(),
            Coder::Gif(picture) => picture.finish(),
        }
    }
}

/// 作っている途中の絵。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Draft {
    /// Initialize で読み取った設定。
    pub settings: Settings,
    /// Initialize で読み取った量子化の表とハフマン表。
    pub tables: Box<Custom>,
    /// SetSize の大きさ。
    pub size: Option<Size>,
    /// SetPixelFormat で決まった画素の形式。
    pub pixel: Option<Chosen>,
    /// 1 メートルの画素数 (横と縦)。決めていなければ `None`。
    pub density: Option<[u32; 2]>,
    /// 灰色の源を索引で書くために調べた値。
    pub grays: Option<Grays>,
    /// SetPalette の色。
    pub colors: Vec<u32>,
    /// 書いた行の数。
    pub written: u32,
    /// 書き始めたファイル。
    pub writer: Option<Coder>,
    /// 行の書き出しに失敗したか。
    pub failed: bool,
}

/// 絵の段階。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub enum Stage {
    /// Initialize の前。
    #[default]
    Blank,
    /// 大きさや画素を受け取る。
    Open(Draft),
    /// Commit の後。PNG と JPEG は、エンコーダーの Commit で終える書きかけを持つ。
    Done(Option<Coder>),
}

impl Stage {
    /// Initialize の前か。
    ///
    /// # Errors
    ///
    /// Initialize した後は WRONGSTATE。
    ///
    /// # 契約
    /// - 後: Initialize の前なら `Ok` @test(calls_are_refused_out_of_order)
    pub const fn blank(&self) -> Result<(), Refusal> {
        if matches!(self, Stage::Blank) { Ok(()) } else { Err(Refusal::WrongState) }
    }

    /// Initialize。
    ///
    /// # Errors
    ///
    /// 二度目は WRONGSTATE。
    ///
    /// # 契約
    /// - 後: 空の絵を受け取り始める @test(calls_are_refused_out_of_order)
    pub fn open(&mut self, settings: Settings, tables: Custom) -> Result<(), Refusal> {
        self.blank()?;
        *self = Stage::Open(Draft { settings, tables: Box::new(tables), ..Draft::default() });
        Ok(())
    }

    /// 作りかけの絵。
    ///
    /// # Errors
    ///
    /// Initialize の前は NOTINITIALIZED、Commit の後は WRONGSTATE。
    ///
    /// # 契約
    /// - 後: 作りかけの絵を貸す @test(calls_are_refused_out_of_order)
    pub const fn draft(&mut self) -> Result<&mut Draft, Refusal> {
        match self {
            Stage::Blank => Err(Refusal::NotInitialized),
            Stage::Open(draft) => Ok(draft),
            Stage::Done(_) => Err(Refusal::WrongState),
        }
    }

    /// 絵の Commit。大きさを決めていない絵は、行が無くてもよい。
    ///
    /// # Errors
    ///
    /// Initialize の前と二度目は WRONGSTATE、行が足りなければ UNEXPECTEDSIZE。
    ///
    /// # 契約
    /// - 後: 絵は Commit 済みになる @test(a_frame_commits_once_its_lines_are_written)
    pub fn commit(&mut self) -> Result<(), Refusal> {
        let Stage::Open(draft) = self else { return Err(Refusal::WrongState) };
        if draft.size.is_some_and(|size| draft.written < size.height) {
            return Err(Refusal::UnexpectedSize);
        }
        *self = Stage::Done(draft.writer.take());
        Ok(())
    }
}

impl Draft {
    /// BMP の見出しの版。
    ///
    /// # 契約
    /// - 後: 設定を真にした時だけ V5 @test(only_a_bgra_bitmap_widens_its_header)
    #[must_use]
    pub const fn heading(&self) -> Heading {
        if self.settings.v5 { Heading::V5 } else { Heading::Info }
    }

    /// 次の行が PNG か GIF の書き始めなら、知らせるもの。書き始めは最後のエラーを変える。
    ///
    /// # 契約
    /// - 後: 書き手の無い PNG と GIF だけ知らせる @test(only_a_new_png_announces_its_rows)
    #[must_use]
    pub const fn announces(&self) -> Option<Notice> {
        match (self.pixel, &self.writer) {
            (Some(Chosen::Png(_)), None) => Some(Notice::Rows),
            (Some(Chosen::Gif), None) => Some(Notice::GifRows),
            _ => None,
        }
    }

    /// 一行も書いていない絵。
    ///
    /// # Errors
    ///
    /// 書いた後は WRONGSTATE。
    ///
    /// # 契約
    /// - 後: 書く前なら自分 @test(written_lines_freeze_the_picture)
    pub const fn unwritten(&mut self) -> Result<&mut Draft, Refusal> {
        if self.written != 0 { Err(Refusal::WrongState) } else { Ok(self) }
    }
}
