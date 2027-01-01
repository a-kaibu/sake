//! IDWriteFontFace1 の、グリフの並びの送り幅と字詰め。

use sake_font::sysface::FontFile;
use sake_shape::legacy_pairs;
use sake_winapi::args::{Bool32, ComObject, DataLength};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::cases::DwriteCase;
use crate::faces::calls::{Glyphs, broken, file_of, known_glyph, sized};
use crate::fonts::Look;
use crate::simulate::{self, Simulated};

const S_OK: u32 = 0;
const E_INVALIDARG: u32 = 0x8007_0057;

/// グリフの並びを読んで 4 バイトの語を返す呼び出しの引数。
struct Call {
    this: ComObject,
    count: u32,
    indices: Va,
    out: Va,
}

/// 実体の、呼び出し元の `count` 個のグリフの番号 (実体に無い番号は 0) を `words` へ渡し、返る語を `out` へ書いて S_OK。数が 0 なら何もせず S_OK、
/// 番号の並びが NULL なら `count` 個の 0 の語を `out` へ書いて E_INVALIDARG。
fn per_glyph(mut glyphs: Glyphs<'_>, call: &Call, words: impl FnOnce(Look, &FontFile, usize, &[u16]) -> Result<Vec<u32>, Halt>) -> Result<Answer, Halt> {
    let look = glyphs.table.face(call.this).ok_or_else(|| Halt::Refused(DwriteCase::NotObject.into()))?;
    if call.count == 0 {
        return Ok(Answer::new(S_OK));
    }
    if call.indices.get() == 0 {
        glyphs.guest.write(call.out, &vec![0; sized(call.count, 4)?])?;
        return Ok(Answer::new(E_INVALIDARG));
    }
    let read = glyphs.guest.read_vec(call.indices, sized(call.count, 2)?)?;
    let wanted: Vec<u16> = read.as_chunks().0.iter().map(|pair| known_glyph(u16::from_le_bytes(*pair), look.row.glyphs)).collect();
    let (file, number) = file_of(glyphs.files, look)?;
    let bytes: Vec<u8> = words(look, file, number, &wanted)?.into_iter().flat_map(u32::to_le_bytes).collect();
    glyphs.guest.write(call.out, &bytes)?;
    Ok(Answer::new(S_OK))
}

/// 引数の並び: 実体、グリフの数、番号の並び、書き出し先。
type Listed = (ComObject, DataLength, Va, Va);

/// IDWriteFontFace1::GetDesignGlyphAdvances。
///
/// # Errors
/// 実体でないポインタ。機械に無いか読めない書体のファイル。読み書きできない並びは access violation。
///
/// # 契約
/// - 後: 数が 0 なら何もせず S_OK。番号の並びが NULL なら書き出し先を 0 にして E_INVALIDARG。他は模倣をした送り幅 (横向きなら縦の送り) を書いて S_OK @test(crate::newer::tests::advances_and_kerning_answer_from_the_tables) @test(sake::guests dwadvance::the_default_host_matches_windows)
pub fn get_design_glyph_advances(glyphs: Glyphs<'_>, (this, DataLength(count), indices, out, sideways): (ComObject, DataLength, Va, Va, Bool32)) -> Result<Answer, Halt> {
    per_glyph(glyphs, &Call { this, count, indices, out }, |look, file, number, wanted| {
        let [unit, ..] = look.row.metrics;
        let simulated = Simulated { simulations: look.simulations(), unit, sideways: sideways.0 != 0 };
        let advance = |glyph: &u16| {
            let extent = simulate::extent(file.extent(number, *glyph).ok_or_else(broken)?, simulated);
            Ok(u32::from(if simulated.sideways { extent.height } else { extent.width }))
        };
        wanted.iter().map(advance).collect()
    })
}

/// IDWriteFontFace1::GetKerningPairAdjustments。
///
/// # Errors
/// 実体でないポインタ。機械に無いか読めない書体のファイル。読み書きできない並びは access violation。
///
/// # 契約
/// - 後: 数が 0 なら何もせず S_OK。番号の並びが NULL なら書き出し先を 0 にして E_INVALIDARG。他は次のグリフとの詰め幅 (em の単位) を書いて S_OK @test(crate::newer::tests::advances_and_kerning_answer_from_the_tables) @test(sake::guests dwadvance::the_default_host_matches_windows)
pub fn get_kerning_pair_adjustments(glyphs: Glyphs<'_>, (this, DataLength(count), indices, out): Listed) -> Result<Answer, Halt> {
    per_glyph(glyphs, &Call { this, count, indices, out }, |_, file, number, wanted| {
        let deltas = match file.table(number, *b"kern") {
            Some(table) => legacy_pairs(table, wanted).ok_or_else(broken)?,
            None => vec![0; wanted.len()],
        };
        Ok(deltas.into_iter().map(i32::cast_unsigned).collect())
    })
}

/// IDWriteFontFace1::HasKerningPairs。
///
/// # Errors
/// 実体でないポインタ。機械に無いか読めない書体のファイル。
///
/// # 契約
/// - 後: 書体に kern の表があれば TRUE @test(crate::newer::tests::advances_and_kerning_answer_from_the_tables) @test(sake::guests dwadvance::the_default_host_matches_windows)
pub fn has_kerning_pairs(glyphs: Glyphs<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let look = glyphs.table.face(this).ok_or_else(|| Halt::Refused(DwriteCase::NotObject.into()))?;
    let (file, number) = file_of(glyphs.files, look)?;
    Ok(Answer::new(u32::from(file.table(number, *b"kern").is_some())))
}
