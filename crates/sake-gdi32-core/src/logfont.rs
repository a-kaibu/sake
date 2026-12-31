//! 論理フォント (LOGFONTA の形) と、その名前が対応づいた実体。

#[cfg(test)]
mod tests;
pub mod calls;
pub mod written;

use sake_kernel32_core::codepage::CodePage;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

pub use crate::faces::FACE_LEN;
use crate::faces::kept_face;
use self::written::Written;

/// LOGFONTA の大きさ。
pub const LOGFONT_LEN: u32 = 60;
/// LOGFONTA の名前の前の部分の大きさ (高さから lfPitchAndFamily まで)。
pub const HEADER_LEN: usize = 28;

/// 機械のフォントの面 (Gdi の system のファイルの添字と、その中の面の添字)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct SystemFace {
    /// ファイルの添字。
    pub file: usize,
    /// ファイルの中の面の添字。
    pub face: usize,
    /// 面を選んだ機械の既定の ANSI コードページ (文字集合と TEXTMETRIC の文字と形を決める)。
    pub code_page: CodePage,
    /// 面を選んだ訳。
    pub choice: Choice,
}

/// 機械のフォントの面を選んだ訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Choice {
    /// 頼んだ名前が面の名前。
    Named,
    /// 頼んだ名前がレジストリの FontSubstitutes の別名。
    Substituted,
    /// 頼んだ名前が、寸法は Tahoma で日本語の字をこの面につなぐ別名 MS Shell Dlg 2 (`ShellFont`)。
    Shell,
    /// 頼んだ名前の面が無く、文字集合で選んだ。
    Mapped,
}

/// 名前の無いときに面を選ぶ、論理フォントの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// lfCharSet。
    pub charset: u8,
    /// lfPitchAndFamily。
    pub pitch_and_family: u8,
}

/// 名前と寸法だけで作るフォントの欄。
#[derive(Clone, Copy, Debug)]
pub struct Plain {
    /// lfHeight。
    pub height: i32,
    /// lfWeight。
    pub weight: u32,
    /// lfCharSet。
    pub charset: u8,
    /// lfQuality。
    pub quality: u8,
    /// lfFaceName。
    pub face: [u8; FACE_LEN],
}

/// 論理フォント (LOGFONTA の形)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Font {
    /// 名前の前の 7 語 (高さ、幅、傾き 2 つ、太さ、4 つの印のバイト、4 つの精度と形のバイト)。
    pub(crate) header: [u32; 7],
    /// 名前の欄の 32 バイト (後ろを NUL で埋める)。A の関数で作れば多くても 31 バイト、CreateFontIndirectW で作れば
    /// ANSI にした名前が欄を埋めて NUL の無いこともある (guest/fontw.ja-golden の ascii32・wide16)。
    pub(crate) face: [u8; FACE_LEN],
    /// 対応づいたフォント。作るときに名前が一致したメモリのフォントか機械のフォントの面があれば決まる。
    pub bound: Bound,
    /// W の関数が書いた名前の欄と DESIGNVECTOR の印。`None` は A の関数で作ったフォントで、欄は `face` を UTF-16 にしたもの。
    pub(crate) written: Option<Written>,
    /// 字の画素が Windows と違っても描くか。
    pub glyphs: Glyphs,
}

/// フォントの字の画素を Windows に合わせる決まり。こた が認めた例外は MessageBox の書体の Segoe UI だけ (docs/measured/user32.md の
/// MessageBoxA)。例外を付けるのは [`sake-gdi32` の `Gdi::message_font`] だけで、LOGFONT から作り直したフォントには付かない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Glyphs {
    /// Windows と同じ画素にできる字だけを描き、他は断る。
    Measured,
    /// 命令を実行できない字も、命令を使わない輪郭で描く。
    MessageBox,
}

/// 論理フォントが名前で対応づいた実体。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Bound {
    /// 対応づくフォントが無い。
    Nothing,
    /// 登録したフォント (AddFontMemResourceEx・AddFontResourceEx、Gdi の memfonts の登録の番号)。
    Memory(u32),
    /// 機械のフォントの面 (Gdi の system の添字)。
    System(SystemFace),
    /// 日本語版 Windows のビットマップの書体 "MS Sans Serif"。
    Raster,
}

impl Font {
    /// 標準のオブジェクトの表 (build.rs が guest/stock.golden から作る `OUT_DIR/stock_table.rs`) のフォント。
    /// 名前は build.rs が最初の NUL で切って後ろを 0 で埋める。
    ///
    /// # 契約
    /// - 後: その 7 語と名前で、メモリのフォントに対応づかない @test(sake::guests stock::the_default_host_matches_windows)
    #[must_use]
    pub const fn stock_font(header: [u32; 7], face: [u8; FACE_LEN]) -> Font {
        Font { header, face, bound: Bound::Nothing, written: None, glyphs: Glyphs::Measured }
    }

    /// `fields` の欄を持つ、どれにも対応づいていないフォント。ほかの欄は 0。
    #[must_use]
    pub const fn named(fields: Plain) -> Font {
        let charset = u32::from_le_bytes([0, 0, 0, fields.charset]);
        let header = [fields.height.cast_unsigned(), 0, 0, 0, fields.weight, charset, u32::from_le_bytes([0, 0, fields.quality, 0])];
        Font { header, face: fields.face, bound: Bound::Nothing, written: None, glyphs: Glyphs::Measured }
    }

    /// lfPitchAndFamily を置き換える。
    pub const fn set_pitch_and_family(&mut self, value: u8) {
        let [precision, clip, quality, _] = self.header[6].to_le_bytes();
        self.header[6] = u32::from_le_bytes([precision, clip, quality, value]);
    }

    /// W の関数が書いた名前の欄と印。A の関数で作ったフォントは `None`。
    #[must_use]
    pub const fn written(&self) -> Option<&Written> {
        self.written.as_ref()
    }

    /// 名前の欄の 32 バイト。
    #[must_use]
    pub const fn face(&self) -> &[u8; FACE_LEN] {
        &self.face
    }

    /// 名前の前の 7 語。
    ///
    /// # 契約
    /// - 後: 作ったときの 7 語 @test(sake::guests dxfont::the_default_host_matches_windows)
    #[must_use]
    pub const fn header(&self) -> &[u32; 7] {
        &self.header
    }

    /// 対応づいた登録したフォントの登録の番号。対応づいていなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 作るときに名前が一致した登録が無ければ `None`
    /// - 後: 作るときに名前が一致した登録の番号 @test(sake::guests gdifont::the_default_host_matches_windows)
    #[must_use]
    pub const fn bound_memfont_id(&self) -> Option<u32> {
        match self.bound {
            Bound::Memory(id) => Some(id),
            Bound::Nothing | Bound::Raster | Bound::System(_) => None,
        }
    }

    /// メモリフォントの計測と描画に使う高さ。GetObjectA に返す元の値は変えない。
    ///
    /// # 契約
    /// - 後: 符号付きの lfHeight。0 は em 高さ 18 を指定する -18 として扱う @test(sake::guests gdifont0::the_default_host_matches_windows)
    #[must_use]
    pub const fn effective_height(&self) -> i32 {
        match self.header[0].cast_signed() {
            0 => -18,
            height => height,
        }
    }

    /// # 契約
    /// - 後: lfWeight の 32 ビットの値 @test(sake::guests gdifont::the_default_host_matches_windows)
    #[must_use]
    pub const fn weight(&self) -> u32 {
        self.header[4]
    }

    /// # 契約
    /// - 後: 太字を合成する太さ (700 以上) なら真 @test(sake::guests gdifont::the_default_host_matches_windows)
    #[must_use]
    pub const fn is_bold(&self) -> bool {
        self.weight() >= 700
    }

    /// # 契約
    /// - 後: lfItalic が 0 以外なら真 @test(sake::guests gdifont::the_default_host_matches_windows)
    #[must_use]
    pub const fn is_italic(&self) -> bool {
        self.header[5].to_le_bytes()[0] != 0
    }

    /// # 契約
    /// - 後: lfUnderline か lfStrikeOut が 0 以外なら真 @test(sake::guests sysfont::the_default_host_matches_windows)
    #[must_use]
    pub const fn is_decorated(&self) -> bool {
        let bytes = self.header[5].to_le_bytes();
        bytes[1] != 0 || bytes[2] != 0
    }

    /// # 契約
    /// - 後: lfCharSet (Windows 実機 guest/sysfont.golden: システムのフォントの tmCharSet は頼んだ値) @test(sake::guests sysfont::the_default_host_matches_windows)
    #[must_use]
    pub const fn charset(&self) -> u8 {
        self.header[5].to_le_bytes()[3]
    }

    /// # 契約
    /// - 後: lfWidth の符号付きの値 @test(sake::guests glyphwidths::the_default_host_matches_windows)
    #[must_use]
    pub const fn width(&self) -> i32 {
        self.header[1].cast_signed()
    }

    /// lfEscapement か lfOrientation が 0 以外なら真。
    #[must_use]
    pub const fn is_turned(&self) -> bool {
        self.header[2] != 0 || self.header[3] != 0
    }

    /// 名前の無いときに機械のフォントの面を選ぶ欄。
    ///
    /// # 契約
    /// - 後: lfCharSet と lfPitchAndFamily @test(sake::guests japan::facefall::the_japanese_host_matches_windows)
    #[must_use]
    pub const fn asked(&self) -> Asked {
        Asked { charset: self.charset(), pitch_and_family: self.header[6].to_le_bytes()[3] }
    }

    /// # 契約
    /// - 後: lfQuality @test(sake::guests textsys::the_default_host_matches_windows)
    #[must_use]
    pub const fn quality(&self) -> u8 {
        self.header[6].to_le_bytes()[2]
    }

    /// 名前 (lfFaceName の最初の NUL の前のバイト)。
    ///
    /// # 契約
    /// - 後: 名前の最初の 0 の前のバイト @test(sake::guests sysfont::the_default_host_matches_windows)
    #[must_use]
    pub fn name(&self) -> &[u8] {
        before_nul(&self.face)
    }

    /// # 契約
    /// - 後: lfCharSet が SHIFTJIS_CHARSET (128) なら真 @test(sake::guests gdifont::the_default_host_matches_windows)
    #[must_use]
    pub const fn is_shiftjis(&self) -> bool {
        self.header[5].to_le_bytes()[3] == 0x80
    }

    /// LOGFONTA の 60 バイト (名前の NUL の後ろは 0)。
    ///
    /// # 契約
    /// - 後: 名前の前の 7 語と、NUL で終わり 0 で埋めた名前の 60 バイト @test(sake::translated guest::stock::the_translated_run_matches_windows)
    #[must_use]
    pub fn logfont(&self) -> [u8; 60] {
        let mut bytes = [0u8; 60];
        let (head, face) = bytes.split_at_mut(HEADER_LEN);
        for (slot, word) in head.as_chunks_mut::<4>().0.iter_mut().zip(self.header) {
            *slot = word.to_le_bytes();
        }
        for (slot, byte) in face.iter_mut().zip(self.face) {
            *slot = byte;
        }
        bytes
    }

    /// LOGFONTA の 60 バイトから。名前は最初の NUL まで、多くても 31 バイト。
    ///
    /// # 契約
    /// - 後: 名前の前の 7 語と、名前の最初の NUL の前の (多くても 31 の) バイト。後ろは 0 @test(sake::translated guest::fonts::the_translated_run_matches_windows)
    #[must_use]
    pub fn from_logfont(bytes: &[u8; 60]) -> Font {
        let (head, face) = bytes.split_at(HEADER_LEN);
        let header = header_words(head);
        let kept = kept_face(face);
        Font { header, face: kept, bound: Bound::Nothing, written: None, glyphs: Glyphs::Measured }
    }

    /// 名前の NUL までのバイトの数 (NUL を含む)。
    ///
    /// # 契約
    /// - 後: 名前の最初の 0 の位置に 1 を足した数 (31 バイトの名前は 32)。NUL の無い 32 バイトの名前も 32 @test(sake::translated guest::fonts::the_translated_run_matches_windows)
    #[must_use]
    pub fn face_len(&self) -> usize {
        let mut len = 0usize;
        for &byte in &self.face {
            if byte == 0 {
                break;
            }
            len = len.saturating_add(1);
        }
        len.saturating_add(1).min(FACE_LEN)
    }
}

/// 名前の欄 `units` の、最初の NUL の前。
///
/// # 契約
/// - 後: NUL があればその前まで、無ければ全体 @test(the_name_stops_at_the_first_nul)
#[must_use]
pub fn before_nul<T: Copy + Default + PartialEq>(units: &[T]) -> &[T] {
    let end = units.iter().position(|unit| *unit == T::default());
    end.and_then(|end| units.get(..end)).absent(Absent::NotFound, units)
}

/// LOGFONT の名前の前の 28 バイト `head` を 7 つの語にする (足りない語は 0)。
pub(crate) fn header_words(head: &[u8]) -> [u32; 7] {
    let mut header = [0u32; 7];
    for (word, slot) in header.iter_mut().zip(head.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*slot);
    }
    header
}
