//! 色の字の分け方 (IDWriteFactory2・IDWriteFactory4 の TranslateColorGlyphRun)。
//!
//! 色の表を持たない書体の字の並びは、どの引数でも DWRITE_E_NOCOLOR を答える (Windows 実機 guest/dwfall.golden の color)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_font::sysface::FontFile;
use sake_winapi::args::{ComObject, EnumNumber, Flags, Index, SingleBits};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use crate::cases::DwriteCase;
use crate::faces::calls::file_of;
use crate::{collections, factory::makers};

/// DWRITE_E_NOCOLOR: 色の字が無い。
const E_NOCOLOR: u32 = 0x8898_500C;

/// 書体の色の表の名前。どれも無い書体に色の字は無い。
const COLOR_TABLES: [[u8; 4]; 4] = [*b"COLR", *b"SVG ", *b"CBDT", *b"sbix"];

/// 工場と書体の実体の表。
pub trait Table: collections::Table + makers::Table {}

/// 方法が借りるもの。
pub struct Colors<'a> {
    /// オブジェクトの表。
    pub table: &'a dyn Table,
    /// 機械の書体のファイル。
    pub files: &'a [FontFile],
    /// 呼び出し元のメモリ。
    pub guest: Guest<'a>,
}

/// 色の表 (`COLR`・`SVG `・`CBDT`・`sbix`) のそれぞれを持つか `held` の書体の答え。
///
/// # 契約
/// - 拒む: 色の表を一つでも持てば `None`
/// - 後: 一つも無ければ DWRITE_E_NOCOLOR @kani(dwrite_color_tables)
#[must_use]
pub const fn uncolored(held: [bool; 4]) -> Option<u32> {
    match held {
        [false, false, false, false] => Some(E_NOCOLOR),
        _ => None,
    }
}

/// 工場 `factory` の、字の並び `run` (DWRITE_GLYPH_RUN) を色の層へ分けた並びを `out` へ書く。
///
/// # 契約
/// - 後: 出力先を NULL にして DWRITE_E_NOCOLOR。最後のエラーは変えない @test(tests::a_run_needs_a_factory_and_a_face) @test(sake::guests dwfall::the_default_host_matches_windows)
fn layered(mut colors: Colors<'_>, factory: ComObject, run: Va, out: WordOut) -> Result<Answer, Halt> {
    let refused = || Halt::Refused(DwriteCase::NotObject.into());
    if !colors.table.is_factory(factory) {
        return Err(refused());
    }
    colors.guest.write(out.at(), &out.encoded(0))?;
    let face = u32::from_le_bytes(colors.guest.read(run)?);
    let look = colors.table.face(ComObject(face)).ok_or_else(refused)?;
    let (file, index) = file_of(colors.files, look)?;
    uncolored(COLOR_TABLES.map(|tag| file.table(index, tag).is_some())).map(Answer::new).ok_or_else(|| Halt::Refused(DwriteCase::ColorFont.into()))
}

/// IDWriteFactory2::TranslateColorGlyphRun の引数。
type Run = (ComObject, SingleBits, SingleBits, Va, Va, EnumNumber, Va, Index, WordOut);

/// IDWriteFactory4::TranslateColorGlyphRun の引数。
type Run4 = (ComObject, SingleBits, SingleBits, Va, Va, Flags, EnumNumber, Va, Index, WordOut);

/// IDWriteFactory2::TranslateColorGlyphRun。
///
/// # Errors
/// 工場でないポインタ。実体でない書体。機械に無いファイルか色の表を持つ書体。読めない並びと書けない出力先。
///
/// # 契約
/// - 後: 色の表の無い書体なら DWRITE_E_NOCOLOR。原点・説明・測り方・変換・色の組は答えを変えない @test(tests::a_run_needs_a_factory_and_a_face) @test(sake::guests dwfall::the_default_host_matches_windows)
pub fn translate_color_glyph_run(colors: Colors<'_>, (this, _, _, run, _, _, _, _, out): Run) -> Result<Answer, Halt> {
    layered(colors, this, run, out)
}

/// IDWriteFactory4::TranslateColorGlyphRun。
///
/// # Errors
/// [`translate_color_glyph_run`] と同じ。
///
/// # 契約
/// - 後: 色の表の無い書体なら DWRITE_E_NOCOLOR。求める形も答えを変えない @test(tests::a_run_needs_a_factory_and_a_face) @test(sake::guests dwfall::the_default_host_matches_windows)
pub fn translate_color_glyph_run_4(colors: Colors<'_>, (this, _, _, run, _, _, _, _, _, out): Run4) -> Result<Answer, Halt> {
    layered(colors, this, run, out)
}
