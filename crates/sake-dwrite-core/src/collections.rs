//! システムの書体の集まりと書体の、読むだけの方法。

use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use sake_save::Save;

use crate::cases::DwriteCase;
use crate::fonts::{Collections, FamilyRow, Look, Word, family_named};
use crate::strings::STRING_LIMIT;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
pub(crate) mod tests;

/// S_OK。
const S_OK: u32 = 0;

/// 家族の分け方 (DWRITE_FONT_FAMILY_MODEL)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Model {
    /// 活字の家族 (TYPOGRAPHIC)。
    Typographic,
    /// 太さ・幅・傾き (WEIGHT_STRETCH_STYLE)。
    Shapes,
}

/// 番号の家族の分け方。
///
/// # 契約
/// - 後: 0 は活字の家族、他は太さ・幅・傾き @kani(dwrite_family_models) @test(sake::guests dwcollect::the_default_host_matches_windows)
#[must_use]
pub const fn model_of(number: u32) -> Model {
    if number == 0 { Model::Typographic } else { Model::Shapes }
}

/// 機械 `machine` の、分け方 `model` の家族の並び。
///
/// # 契約
/// - 後: 分け方と、更新を確かめた後かで決まる並び @test(tests::a_collection_counts_its_families) @test(sake::guests dwfonts::the_default_host_matches_windows)
#[must_use]
pub const fn rows(machine: &'static Collections, model: Model, renewed: bool) -> &'static [FamilyRow] {
    match (model, renewed) {
        (Model::Shapes, false) => machine.shapes,
        (Model::Shapes, true) => machine.shapes_renewed,
        (Model::Typographic, false) => machine.typographic,
        (Model::Typographic, true) => machine.typographic_renewed,
    }
}

/// オブジェクトの表の、集まりと書体の引き方。
pub trait Table {
    /// ポインタ `this` の集まりの分け方と、更新を確かめた後かどうか。集まりのポインタでなければ `None`。
    fn collection(&self, this: ComObject) -> Option<(Model, bool)>;
    /// ポインタ `this` の書体。書体のポインタでなければ `None`。
    fn font(&self, this: ComObject) -> Option<Look>;
    /// ポインタ `this` の書体の実体の書体。実体のポインタでなければ `None`。
    fn face(&self, this: ComObject) -> Option<Look>;
    /// ポインタ `this` の書体の実体の種類 (DWRITE_FONT_FACE_TYPE)。実体のポインタでなければ `None`。
    fn face_type(&self, this: ComObject) -> Option<u32>;
}

/// 書体の値を答える方法が、ポインタを何として引くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    /// IDWriteFont。
    Font,
    /// IDWriteFontFace。
    Face,
}

/// 方法が借りる、オブジェクトの表と呼び出し元のメモリと機械の書体。
pub struct Fonts<'a> {
    /// 書体の値を引くポインタの種類。
    pub subject: Subject,
    /// オブジェクトの表。
    pub table: &'a dyn Table,
    /// 呼び出し元のメモリ。
    pub guest: Guest<'a>,
    /// 機械の ANSI コードページの書体の集まり。
    pub machine: &'static Collections,
}

pub(crate) fn not_object() -> Halt {
    Halt::Refused(DwriteCase::NotObject.into())
}

impl Fonts<'_> {
    /// ポインタ `this` の書体。
    ///
    /// # Errors
    /// [`Subject`] の種類でないポインタ。
    pub fn look(&self, this: ComObject) -> Result<Look, Halt> {
        match self.subject {
            Subject::Font => self.table.font(this),
            Subject::Face => self.table.face(this),
        }
        .ok_or_else(not_object)
    }
}

/// 集まり `this` の家族の並び。
fn families(fonts: &Fonts<'_>, this: ComObject) -> Result<&'static [FamilyRow], Halt> {
    let (model, renewed) = fonts.table.collection(this).ok_or_else(not_object)?;
    Ok(rows(fonts.machine, model, renewed))
}

/// 書体 `this` の番号の値 `word` を返す。
///
/// # 契約
/// - 拒む: [`Subject`] の種類でないポインタなら扱わない使い方
/// - 後: [`Look::look_number`] の値 @test(tests::a_font_answers_its_numbers) @test(sake::guests dwsim::the_default_host_matches_windows)
pub(crate) fn number(fonts: &Fonts<'_>, this: ComObject, word: Word) -> Result<Answer, Halt> {
    Ok(Answer::new(fonts.look(this)?.look_number(word)))
}

/// IDWriteFont::GetWeight。
///
/// # Errors
/// 書体でないポインタ。
///
/// # 契約
/// - 後: 太さ (足した太字の模倣は 700) @test(tests::a_font_answers_its_numbers) @test(sake::guests dwfonts::the_default_host_matches_windows)
pub fn get_weight(fonts: Fonts<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    number(&fonts, this, Word::Weight)
}

/// IDWriteFont::GetStretch。
///
/// # Errors
/// 書体でないポインタ。
///
/// # 契約
/// - 後: 幅 @test(tests::a_font_answers_its_numbers) @test(sake::guests dwfonts::the_default_host_matches_windows)
pub fn get_stretch(fonts: Fonts<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    number(&fonts, this, Word::Stretch)
}

/// IDWriteFont::GetStyle。
///
/// # Errors
/// 書体でないポインタ。
///
/// # 契約
/// - 後: 傾き (足した斜体の模倣は 1) @test(tests::a_font_answers_its_numbers) @test(sake::guests dwfonts::the_default_host_matches_windows)
pub fn get_style(fonts: Fonts<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    number(&fonts, this, Word::Style)
}

/// IDWriteFont::IsSymbolFont と IDWriteFontFace::IsSymbolFont。
///
/// # Errors
/// 書体でないポインタ。
///
/// # 契約
/// - 後: 記号の書体なら 1 @test(tests::a_font_answers_its_numbers) @test(sake::guests dwfonts::the_default_host_matches_windows)
pub fn is_symbol_font(fonts: Fonts<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    number(&fonts, this, Word::Symbol)
}

/// IDWriteFont::GetSimulations と IDWriteFontFace::GetSimulations。
///
/// # Errors
/// 書体でないポインタ。
///
/// # 契約
/// - 後: 表の模倣と足した模倣 @test(tests::a_font_answers_its_numbers) @test(sake::guests dwsim::the_default_host_matches_windows)
pub fn get_simulations(fonts: Fonts<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    number(&fonts, this, Word::Simulations)
}

/// IDWriteFont::GetMetrics と IDWriteFontFace::GetMetrics。
///
/// # Errors
/// 書体でないポインタ。書けない出力先。
///
/// # 契約
/// - 後: 設計の寸法の 10 語を書く。最後のエラーは変えない @test(tests::a_font_writes_its_design_metrics) @test(sake::guests dwfonts::the_default_host_matches_windows)
pub fn get_metrics(mut fonts: Fonts<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let look = fonts.look(this)?;
    let bytes: Vec<u8> = look.row.metrics.iter().flat_map(|word| word.to_le_bytes()).collect();
    fonts.guest.write(out, &bytes)?;
    Ok(Answer::new(0))
}

/// IDWriteFontCollection2::GetFontFamilyModel。
///
/// # Errors
/// 集まりでないポインタ。
///
/// # 契約
/// - 後: 活字の家族なら 0、太さ・幅・傾きなら 1 @test(tests::a_collection_counts_its_families) @test(sake::guests dwcollect::the_default_host_matches_windows)
pub fn get_font_family_model(fonts: Fonts<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let (model, _) = fonts.table.collection(this).ok_or_else(not_object)?;
    Ok(Answer::new(match model {
        Model::Typographic => 0,
        Model::Shapes => 1,
    }))
}

/// IDWriteFontCollection::GetFontFamilyCount。
///
/// # Errors
/// 集まりでないポインタ。
///
/// # 契約
/// - 後: 家族の数 @test(tests::a_collection_counts_its_families) @test(sake::guests dwfonts::the_default_host_matches_windows)
pub fn get_font_family_count(fonts: Fonts<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    u32::try_from(families(&fonts, this)?.len()).map(Answer::new).map_err(|_| Halt::Refused(DwriteCase::LongString.into()))
}

/// IDWriteFontCollection::FindFamilyName。
///
/// # Errors
/// 集まりでないポインタ。読めない名前と書けない出力先。
///
/// # 契約
/// - 後: どれかの地域の名前が、大文字と小文字を区別せずに同じ家族の番号と 1、無ければ 0xFFFFFFFF と 0 を書いて S_OK。最後のエラーは変えない @test(tests::a_family_is_found_by_its_name) @test(sake::guests dwfont::the_default_host_matches_windows) @test(sake::guests dwobj::the_default_host_matches_windows)
pub fn find_family_name(mut fonts: Fonts<'_>, (this, name, index, exists): (ComObject, Va, Va, Va)) -> Result<Answer, Halt> {
    let families = families(&fonts, this)?;
    fonts.guest.write(index, &u32::MAX.to_le_bytes())?;
    fonts.guest.write(exists, &0_u32.to_le_bytes())?;
    let name = fonts.guest.wide_string(name, STRING_LIMIT)?.ok_or(Halt::Refused(DwriteCase::LongString.into()))?;
    let position = family_named(families, &name);
    let number = match position {
        Some(position) => u32::try_from(position).map_err(|_| Halt::Refused(DwriteCase::LongString.into()))?,
        None => u32::MAX,
    };
    fonts.guest.write(index, &number.to_le_bytes())?;
    fonts.guest.write(exists, &u32::from(position.is_some()).to_le_bytes())?;
    Ok(Answer::new(S_OK))
}
