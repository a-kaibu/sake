//! 文字の関数の引く、DC に選んだフォント。

use sake_core::end::Broken;
use sake_font::strike::StrikeError;
use sake_font::sysface::{Face, FontFile};
use sake_font::ttf::{Reader, Ttf, tables_at};
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::guest::{Guest, OrFault as _, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::Gdi32Case;
use crate::clipping::shift;
use crate::dc::Hgdi;
use crate::logfont::{Bound, Font, SystemFace};
use crate::memfonts::Registered;
use crate::runs::utf16_bytes;
use crate::state::{Bitmap, DcState, Trace};
use crate::stockraster::Raster;
use crate::typeface::system::{Choice, SystemError};

/// 文字の関数の引くオブジェクトの表と機械のフォント。
pub trait Lettering {
    /// DC の現在の状態。DC でなければ `None`。
    fn state(&self, dc: Hgdi) -> Option<&DcState>;

    /// `handle` が生きているオブジェクトか。
    fn is_live(&self, handle: Hgdi) -> bool;

    /// 消していないフォントの論理フォント。
    fn font(&self, handle: Hgdi) -> Option<&Font>;

    /// 標準の SYSTEM_FONT。
    fn system_font(&self) -> Option<Hgdi>;

    /// 登録の番号 `id` のフォント。
    fn registered(&self, id: u32) -> Option<&Registered>;

    /// 機械のフォントのファイル。
    fn files(&self) -> &[FontFile];

    /// `handle` が点の文字の標準のフォントなら、そのファイルのフォント。
    fn raster(&self, handle: Hgdi) -> Option<&Raster>;

    /// DC に選んだビットマップ `handle`。
    fn bitmap(&self, handle: Hgdi) -> Option<&Bitmap>;

    /// DC `dc` のフォントで、機械のフォントなら跡 `trace` を残す文字列を描いたか、その寸法を読んだ。
    fn text_used(&mut self, dc: Hgdi, trace: Trace);

    /// 空でない字の並びを測った。[`Measured::clears_error`](crate::ansispan::Measured::clears_error) の答え。
    fn measured(&mut self, cached: bool) -> bool;

    /// DC `dc` のフォントを、字の形を決める関数で使った。
    fn used(&mut self, dc: Hgdi);
}

/// 文字の処理の関数の引数のほかに借りるもの。
pub struct Lettered<'a> {
    /// フォントの表。
    pub fonts: &'a mut dyn Lettering,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 既定の ANSI コードページ。
    pub code_page: CodePage,
}

/// 扱わない理由で止まる。
pub(crate) fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// `dc` が DC でないと Windows の答えるハンドルか (NULL と、他の種類の生きたオブジェクト)。
///
/// # 契約
/// - 後: NULL か DC でない生きたオブジェクトなら真 @test(a_null_handle_is_not_a_dc)
#[must_use]
pub fn is_no_dc(fonts: &dyn Lettering, dc: u32) -> bool {
    let handle = Hgdi(dc);
    dc == 0 || (fonts.is_live(handle) && fonts.state(handle).is_none())
}

/// `dc` の写像が平行移動でなければ断る (DC でなければ何もしない)。
pub(crate) fn translated(fonts: &dyn Lettering, dc: u32) -> Result<(), Halt> {
    if let Some(state) = fonts.state(Hgdi(dc)) {
        shift(state)?;
    }
    Ok(())
}

/// `dc` に SYSTEM_FONT が選んであるか。
///
/// # 契約
/// - 拒む: 平行移動でない写像の DC
/// - 後: DC に SYSTEM_FONT が選んであれば真 @test(a_null_handle_is_not_a_dc) @test(sake::guests westfont::the_default_host_matches_windows)
pub fn is_stock(fonts: &dyn Lettering, dc: u32) -> Result<bool, Halt> {
    translated(fonts, dc)?;
    Ok(fonts.state(Hgdi(dc)).zip(fonts.system_font()).is_some_and(|(state, stock)| state.font.handle() == stock))
}

/// 表を読むフォント。
#[derive(Debug)]
pub enum Source<'a> {
    /// メモリかファイルから登録したフォント。
    Registered(&'a Ttf, &'a [u8], &'a Font),
    /// 機械のフォントの面。
    Machine(&'a FontFile, &'a Face, SystemFace, &'a Font),
}

impl Source<'_> {
    /// ファイルの中身と、面の目録の位置。
    ///
    /// # 契約
    /// - 後: 登録したフォントは 0、TTC の面はその目録の位置 @test(sake::guests texttable::the_default_host_matches_windows)
    #[must_use]
    pub fn file(&self) -> (&[u8], usize) {
        match self {
            Source::Registered(_, bytes, _) => (bytes, 0),
            Source::Machine(file, face, ..) => (&file.bytes, face.directory),
        }
    }

    /// タグ `tag` の表。
    ///
    /// # 契約
    /// - 拒む: 無い表は `None`
    /// - 後: 表の中身 @test(sake::guests texttable::the_default_host_matches_windows)
    #[must_use]
    pub fn table(&self, tag: [u8; 4]) -> Option<Reader<'_>> {
        let (bytes, directory) = self.file();
        tables_at(bytes, directory)?.get(tag)
    }
}

/// `dc` に選んだフォントの表。
///
/// # 契約
/// - 拒む: DC でないハンドル、平行移動でない写像、SYSTEM_FONT と MS Shell Dlg 2 と名前の結べないフォント
/// - 後: フォントの中身と論理フォント @test(a_null_handle_is_not_a_dc) @test(sake::guests texttable::the_default_host_matches_windows) @test(sake::guests uspjoin::the_default_host_matches_windows)
pub fn source(fonts: &dyn Lettering, dc: u32) -> Result<Source<'_>, Halt> {
    translated(fonts, dc)?;
    let state = fonts.state(Hgdi(dc)).ok_or_else(|| refused(Gdi32Case::NotDc))?;
    let logical = fonts.font(state.font.handle()).ok_or_else(|| refused(Gdi32Case::NonDefaultFont))?;
    match logical.bound {
        Bound::System(face) if face.choice == Choice::Shell => Err(refused(Gdi32Case::UnmeasuredSystemFont)),
        Bound::System(face) => {
            let file = fonts.files().get(face.file).ok_or(Halt::Broken(Broken::State("機械のフォントのファイルが無い")))?;
            let found = file.faces.get(face.face).ok_or(Halt::Broken(Broken::State("機械のフォントの面が無い")))?;
            Ok(Source::Machine(file, found, face, logical))
        }
        Bound::Memory(id) => {
            let registered = fonts.registered(id).ok_or_else(|| refused(Gdi32Case::NonDefaultFont))?;
            Ok(Source::Registered(&registered.ttf, &registered.bytes, logical))
        }
        Bound::Nothing | Bound::Raster => Err(refused(Gdi32Case::NonDefaultFont)),
    }
}

/// 機械のフォントの寸法を引けない理由の止まり方。
///
/// # 契約
/// - 後: 面が無いなら内部の不変条件の違反、大きさが決まらないなら FontSizeUndetermined、文字が無いなら UnmeasuredCharacter、
///   描けない輪郭なら GlyphNotScanConvertible、他は UnmeasuredSystemFont @test(the_system_errors_keep_their_reasons) @test(sake::guests sysfont::the_default_host_matches_windows)
#[must_use]
pub fn system_halt(error: SystemError) -> Halt {
    match error {
        SystemError::NoFace => Halt::Broken(Broken::State("機械のフォントの面が無い")),
        SystemError::Unsized => refused(Gdi32Case::FontSizeUndetermined),
        SystemError::MissingGlyph => refused(Gdi32Case::UnmeasuredCharacter),
        SystemError::Undrawable => refused(Gdi32Case::GlyphNotScanConvertible),
        SystemError::Strike(StrikeError::NoStrike) => refused(Gdi32Case::GlyphWithoutStrike),
        SystemError::Strike(StrikeError::NoGlyph) => refused(Gdi32Case::MissingStrikeGlyph),
        SystemError::Strike(StrikeError::Unreadable) => refused(Gdi32Case::UnreadableStrike),
        SystemError::Linked => refused(Gdi32Case::LinkedFontGlyph),
        SystemError::Styled | SystemError::Unmeasured => refused(Gdi32Case::UnmeasuredSystemFont),
    }
}

/// ゲストの `len` 単位の文字列。
pub(crate) fn read_units(guest: &mut Guest<'_>, at: Va, len: u32) -> Result<Vec<u16>, Halt> {
    if len.cast_signed() < 0 {
        return Err(refused(Gdi32Case::NegativeLength));
    }
    if len == 0 {
        return Ok(Vec::new());
    }
    let bytes = utf16_bytes(len).ok_or_else(|| refused(Gdi32Case::TooWide))?;
    let bytes = guest.read_vec(at, bytes).or_fault()?.map_err(|_fault| refused(Gdi32Case::UnreadableString))?;
    Ok(bytes.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect())
}

/// ゲストの `len` バイトの文字列。
pub(crate) fn read_bytes(guest: &mut Guest<'_>, at: Va, len: u32) -> Result<Vec<u8>, Halt> {
    if len.cast_signed() < 0 {
        return Err(refused(Gdi32Case::NegativeLength));
    }
    if len == 0 {
        return Ok(Vec::new());
    }
    let len = usize::try_from(len).map_err(|_| refused(Gdi32Case::TooWide))?;
    guest.read_vec(at, len).or_fault()?.map_err(|_fault| refused(Gdi32Case::UnreadableString))
}

/// 出力先に `bytes` を書く。
pub(crate) fn written(guest: &mut Guest<'_>, out: Va, bytes: &[u8]) -> Result<(), Halt> {
    guest.write(out, bytes).or_fault()?.map_err(|_fault| refused(Gdi32Case::UnwritableOut))
}

/// 出力先に `bytes` を書いて TRUE。
pub(crate) fn written_true(lent: &mut Lettered<'_>, out: Va, bytes: &[u8]) -> Result<Answer, Halt> {
    written(&mut lent.guest, out, bytes)?;
    Ok(Answer::new(1))
}

/// 数の答え。
pub(crate) fn count(len: usize) -> Result<Answer, Halt> {
    u32::try_from(len).map(Answer::new).map_err(|_| refused(Gdi32Case::TooWide))
}

#[cfg(test)]
pub(crate) mod tests;
