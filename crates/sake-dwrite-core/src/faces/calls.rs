//! 書体の実体の、機械の書体のファイルを読む方法。準備の順の最後のエラーと、表の区画は [`Needed`] で殻に頼む。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
pub(crate) mod tests;

use sake_font::sysface::FontFile;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::{Bool32, ComObject, DataLength, EnumNumber, Number, SingleBits};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::DwriteCase;
use crate::collections;
use crate::file::calls as file;
use crate::first::Work;
use crate::fonts::Look;
use crate::measure::{Asked, Sizing, Unsnapped, design_metrics, gdi_metrics, recommended, stretched};
use crate::rendering;
use crate::shelf::bytes;
use crate::simulate::{self, Simulated};

/// S_OK。
const S_OK: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// 一つの字の設計の寸法 (DWRITE_GLYPH_METRICS) の大きさ。
const GLYPH_BYTES: usize = 28;
/// 大きすぎる数の要素は持てない。
pub(crate) const FULL: Halt = Halt::Exhausted(kome::Resource::BackingBytes);

/// オブジェクトの表の、書体の実体と描画の設定の引き方。
pub trait Table: collections::Table + rendering::Table + file::Table + crate::unknown::Table {}

/// 方法が借りる、オブジェクトの表と機械の書体のファイルと呼び出し元のメモリ。
pub struct Glyphs<'a> {
    /// オブジェクトの表。
    pub table: &'a dyn Table,
    /// 機械の書体のファイル。
    pub files: &'a [FontFile],
    /// 呼び出し元のメモリ。
    pub guest: Guest<'a>,
}

/// 字の数が `glyphs` の実体での、グリフの番号 `glyph` の指すグリフ。
///
/// # 契約
/// - 後: 実体に在る番号はそのまま、無い番号は 0 @kani(dwrite_known_glyphs)
#[must_use]
pub fn known_glyph(glyph: u16, glyphs: u32) -> u16 {
    if u32::from(glyph) < glyphs { glyph } else { 0 }
}

/// 道筋 `path` の、機械のフォントのファイル。
///
/// # 契約
/// - 拒む: 機械に無ければ `None`
/// - 後: 道筋の最後の名前が、大文字と小文字を区別せずに同じファイル @test(tests::a_file_is_found_by_its_last_name) @test(sake::guests dwface::the_default_host_matches_windows)
#[must_use]
pub fn machine_file<'a>(files: &'a [FontFile], path: &str) -> Option<&'a FontFile> {
    let name = path.rsplit('\\').next()?;
    files.iter().find(|file| file.machine.as_deref().is_some_and(|known| known.eq_ignore_ascii_case(name)))
}

/// 書体 `look` の機械のフォントのファイルと、その中の面の番号。
///
/// # 契約
/// - 拒む: 機械に無ければ `None`
/// - 後: 書体の道筋のファイル @test(tests::a_file_is_found_by_its_last_name) @test(sake::guests dwfall::the_default_host_matches_windows)
#[must_use]
pub fn machine_face(files: &[FontFile], look: Look) -> Option<(&FontFile, usize)> {
    Some((machine_file(files, look.row.path)?, usize::try_from(look.row.index).ok()?))
}

fn look_of(table: &dyn Table, this: ComObject) -> Result<Look, Halt> {
    table.face(this).ok_or_else(|| Halt::Refused(DwriteCase::NotObject.into()))
}

pub(crate) fn file_of(files: &[FontFile], look: Look) -> Result<(&FontFile, usize), Halt> {
    machine_face(files, look).ok_or_else(|| Halt::Refused(DwriteCase::AbsentFontFile.into()))
}

pub(crate) fn broken() -> Halt {
    Halt::Refused(DwriteCase::BrokenFontFile.into())
}

/// `count` 個の `each` バイトの要素の大きさ。
pub(crate) fn sized(count: u32, each: usize) -> Result<usize, Halt> {
    bytes(count, each).ok_or(FULL)
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// IDWriteFontFace::GetGlyphIndices。
///
/// # Errors
/// 実体でないポインタ。機械に無いか読めない書体のファイル。読めない文字と書けない出力先。
///
/// # 契約
/// - 後: 文字ごとのグリフの番号 (無い文字は 0) を書いて S_OK。文字が NULL で数が 0 でなければ、番号に 0 を書いて E_INVALIDARG。最後のエラーは変えない @test(tests::no_characters_give_no_glyphs) @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwobj::the_default_host_matches_windows) @test(sake::guests dwfirstface::the_default_host_matches_windows)
pub fn get_glyph_indices(mut glyphs: Glyphs<'_>, (this, points, count, out): (ComObject, Va, DataLength, Va)) -> Result<Answer, Halt> {
    let look = look_of(glyphs.table, this)?;
    if count.0 == 0 {
        return Ok(Answer::new(S_OK));
    }
    if points.get() == 0 {
        glyphs.guest.write(out, &vec![0; sized(count.0, 2)?])?;
        return Ok(Answer::new(E_INVALIDARG));
    }
    let points = glyphs.guest.read_vec(points, sized(count.0, 4)?)?;
    let (file, face) = file_of(glyphs.files, look)?;
    let mut found = Vec::new();
    for point in points.as_chunks().0.iter().map(|word| u32::from_le_bytes(*word)) {
        found.extend(file.glyph(face, point).ok_or_else(broken)?.to_le_bytes());
    }
    glyphs.guest.write(out, &found)?;
    Ok(Answer::new(S_OK))
}

/// IDWriteFontFace::GetRecommendedRenderingMode。
///
/// # Errors
/// 実体でないポインタ。描画の設定でない `settings`。機械に無い書体のファイル。書けない出力先。
///
/// # 契約
/// - 後: 勧める方法 ([`recommended`]) を書いて S_OK。知らない測り方と NULL の設定は 0 を書いて E_INVALIDARG。最後のエラーは変えない @test(tests::no_settings_recommend_nothing) @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwmode::the_default_host_matches_windows) @test(sake::guests dwedge::the_default_host_matches_windows)
pub fn get_recommended_rendering_mode(mut glyphs: Glyphs<'_>, (this, em, ratio, measuring, settings, out): (ComObject, SingleBits, SingleBits, EnumNumber, ComObject, Va)) -> Result<Answer, Halt> {
    let look = look_of(glyphs.table, this)?;
    glyphs.guest.write(out, &[0; 4])?;
    if settings.0 == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let chosen = glyphs.table.params(settings).ok_or_else(|| Halt::Refused(DwriteCase::NotObject.into()))?.old_mode();
    let (file, face) = file_of(glyphs.files, look)?;
    let gasp = file.table(face, *b"gasp").absent_default(Absent::NotFound);
    let Some(mode) = recommended(Asked { chosen, measuring: measuring.0 }, Sizing { em: em.0, ratio: ratio.0 }, gasp) else { return Ok(Answer::new(E_INVALIDARG)) };
    glyphs.guest.write(out, &mode.to_le_bytes())?;
    Ok(Answer::new(S_OK))
}

/// ゲストの `at` の DWRITE_MATRIX の 6 語。
pub(crate) fn matrix_at(glyphs: &mut Glyphs<'_>, at: Va) -> Result<[u32; 6], Halt> {
    let read = glyphs.guest.read::<24>(at)?;
    let mut matrix = [0; 6];
    for (into, word) in matrix.iter_mut().zip(read.as_chunks().0) {
        *into = u32::from_le_bytes(*word);
    }
    Ok(matrix)
}

/// IDWriteFontFace::GetGdiCompatibleMetrics。
///
/// # Errors
/// 実体でないポインタ。読めない VDMX の表。読めない行列と書けない出力先。
///
/// # 契約
/// - 後: 画素に合わせた寸法 ([`gdi_metrics`]) の 10 語を書いて S_OK。大きさか比が 0 より大きくないか、行列が NaN を含めば全て 0 を書いて E_INVALIDARG。最後のエラーは変えない @test(tests::a_size_of_zero_gives_zero_metrics) @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwedge::the_default_host_matches_windows)
pub fn get_gdi_compatible_metrics(mut glyphs: Glyphs<'_>, (this, em, ratio, transform, out): (ComObject, SingleBits, SingleBits, Va, Va)) -> Result<Answer, Halt> {
    let look = look_of(glyphs.table, this)?;
    let stretch = if transform.get() == 0 {
        Some(1.0)
    } else {
        let matrix = matrix_at(&mut glyphs, transform)?;
        stretched(matrix)
    };
    let metrics = match stretch {
        // VDMX の表は機械のファイルにしか無い。ファイルの無い書体は設計の寸法から合わせる (guest/dwface・dwedge の Windows の出力と一致)。
        Some(stretch) => {
            let vdmx = machine_face(glyphs.files, look).and_then(|(file, index)| file.table(index, *b"VDMX"));
            match gdi_metrics(look.row.metrics, Sizing { em: em.0, ratio: ratio.0 }, stretch, vdmx) {
                Ok(metrics) => Some(metrics),
                Err(Unsnapped::Sizing) => None,
                Err(Unsnapped::Table) => return Err(broken()),
            }
        }
        None => None,
    };
    let result = if metrics.is_some() { S_OK } else { E_INVALIDARG };
    let written: Vec<u8> = metrics.absent_default(Absent::Omitted).iter().flat_map(|word: &u16| word.to_le_bytes()).collect();
    glyphs.guest.write(out, &written)?;
    Ok(Answer::new(result))
}

/// 殻への頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Needed {
    /// この仕事がプロセスで初めてなら、最後のエラーを 0 にする。
    Works(Work),
    /// 書体の実体 `face` の表 `tag` の区画。
    Table {
        /// 実体。
        face: u32,
        /// 表の名前。
        tag: u32,
    },
}

impl Ask for Needed {
    /// 表の区画の番地と大きさ。表が無いときと、仕事の頼みは `None`。
    type Reply = Option<(u32, u32)>;
}

/// 設計の寸法の、書く前の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Measured {
    /// 出力先。
    out: Va,
    /// 書く語。
    words: Vec<u32>,
}

/// IDWriteFontFace::GetDesignGlyphMetrics。
///
/// 後: グリフごとの設計の寸法の 7 語を書いて S_OK。実体に無い番号はグリフ 0 の寸法。NULL の番号は寸法を全て 0 にして E_INVALIDARG。書体の実体の寸法の準備が初めてなら最後のエラーが 0。
pub struct GetDesignGlyphMetrics;

impl Operation for GetDesignGlyphMetrics {
    type Args = (ComObject, Va, DataLength, Va, Bool32);
    type State<'a> = Glyphs<'a>;
    type Ask = Needed;
    type Next = Measured;

    /// # 契約
    /// - 後: 寸法を求めて、設計の寸法の準備を頼む @test(tests::no_glyph_numbers_zero_the_metrics) @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwfirstface::the_default_host_matches_windows) @test(sake::guests dwfirsttable::the_default_host_matches_windows)
    fn start(mut glyphs: Glyphs<'_>, (this, numbers, count, out, sideways): Self::Args) -> Result<Step<Needed, Measured>, Halt> {
        let look = look_of(glyphs.table, this)?;
        if numbers.get() == 0 {
            glyphs.guest.write(out, &vec![0; sized(count.0, GLYPH_BYTES)?])?;
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        let read = glyphs.guest.read_vec(numbers, sized(count.0, 2)?)?;
        let (file, face) = file_of(glyphs.files, look)?;
        let [unit, ..] = look.row.metrics;
        let mut words = Vec::new();
        for pair in read.as_chunks().0 {
            let glyph = known_glyph(u16::from_le_bytes(*pair), look.row.glyphs);
            let extent = file.extent(face, glyph).ok_or_else(broken)?;
            let simulated = Simulated { simulations: look.simulations(), unit, sideways: sideways.0 != 0 };
            words.extend(design_metrics(simulate::extent(extent, simulated)).map(i32::cast_unsigned));
        }
        Ok(Step::Ask(Needed::Works(Work::Design), Measured { out, words }))
    }

    fn resume(mut glyphs: Glyphs<'_>, next: Measured, _: Option<(u32, u32)>) -> Result<Step<Needed, Measured>, Halt> {
        glyphs.guest.write(next.out, &words(&next.words))?;
        Ok(Step::Done(Answer::new(S_OK)))
    }
}

/// 表を渡す続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Lending {
    /// 表の区画を待つ。
    Table([Va; 4]),
    /// 書く四つの語を持って、表の準備を待つ。
    Works([Va; 4], [u32; 4]),
}

/// IDWriteFontFace::TryGetFontTable。
///
/// 後: 表が在れば、中身の区画と大きさと、NULL の印、1 を書く。同じ表は何度取っても同じ区画。無ければ NULL・0・NULL・0 を書く。答えはどちらも S_OK。書体の表の準備が初めてなら最後のエラーが 0。
pub struct TryGetFontTable;

impl Operation for TryGetFontTable {
    type Args = (ComObject, Number, Va, Va, Va, Va);
    type State<'a> = Glyphs<'a>;
    type Ask = Needed;
    type Next = Lending;

    /// # 契約
    /// - 後: 表の区画を頼む @test(tests::a_table_is_written_as_four_words) @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwfirsttable::the_default_host_matches_windows) @test(sake::guests dwedge::the_default_host_matches_windows)
    fn start(glyphs: Glyphs<'_>, (this, tag, data, size, context, exists): Self::Args) -> Result<Step<Needed, Lending>, Halt> {
        look_of(glyphs.table, this)?;
        Ok(Step::Ask(Needed::Table { face: this.0, tag: tag.0 }, Lending::Table([data, size, context, exists])))
    }

    fn resume(mut glyphs: Glyphs<'_>, next: Lending, reply: Option<(u32, u32)>) -> Result<Step<Needed, Lending>, Halt> {
        match next {
            Lending::Table(places) => {
                let values = reply.map(|(base, size)| [base, size, 0, 1]).absent(Absent::Omitted, [0; 4]);
                Ok(Step::Ask(Needed::Works(Work::Table), Lending::Works(places, values)))
            }
            Lending::Works(places, values) => {
                for (out, word) in places.into_iter().zip(values) {
                    glyphs.guest.write(out, &word.to_le_bytes())?;
                }
                Ok(Step::Done(Answer::new(S_OK)))
            }
        }
    }
}
