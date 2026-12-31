//! 文字をグリフにして置く関数 (ScriptShape・ScriptPlace)。
//!
//! 答えは Windows 実機 (guest/uspshape.golden、guest/uspmarks.golden) で測った。計算は sake-usp10-core。

use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::args::Hdc;
use sake_winapi::step::Answer;
use sake_winapi::step::Halt;
use sake_gdi32_core::logfont::Font;
use sake_gdi32_core::shaping;
use crate::cases::Usp10Case;
use crate::Uniscribe;
use crate::refused;
use crate::cleared;
use sake_num::{Absent, OrAbsent as _};
use sake_usp10_core::places::{offsets_len, script_of};
use sake_usp10_core::kinds::kind_of;
use sake_usp10_core::place::{Placed, edges, placeable};
use sake_usp10_core::shape::{Glyphs, Letter, glyph_of, takes, unshaped_mark, wants_digits};

use crate::cache::{Held, cached_font, glyph_sides};
use crate::justify::GlyphCount;
use crate::memory::{read_unit, read_units, store_bytes, write_steps, write_units, write_words};
use crate::script::{E_INVALIDARG, S_OK, SCRIPT_BITS};

sake_winapi::word_args! {
    i32, u32::cast_signed;
    /// 一つの部分の文字の数。
    ShapeChars,
    /// グリフを書く部屋の数。
    GlyphRoom,
}
sake_winapi::portable_low!(ShapeChars, GlyphRoom);

/// E_PENDING: SCRIPT_CACHE が空で、DC も無い。
pub(crate) const E_PENDING: u32 = 0x8000_000A;
/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000E;
/// E_FAIL。
const E_FAIL: u32 = 0x8000_4005;
/// USP_E_SCRIPT_NOT_IN_FONT: 書体が文字の種類の字を持たない。
const NOT_IN_FONT: u32 = 0x8004_0200;
/// SCRIPT_ANALYSIS の fNoGlyphIndex: グリフの番号の代わりに文字のまま扱う。
const NO_GLYPH_INDEX: u16 = 0x8000;

/// 書体から引いたグリフの並び。文字と同じ数。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Shaped {
    /// グリフの番号。
    pub(crate) glyphs: Vec<u16>,
    /// SCRIPT_VISATTR。
    pub(crate) visible: Vec<u16>,
}

/// SCRIPT_ANALYSIS の語。
///
/// # 契約
/// - 拒む: 読めない場所、文字の種類と fNoGlyphIndex の他のビット (右から左・前後の繋がり・論理の順) なら `Refused`
/// - 後: 文字の種類と fNoGlyphIndex @test(sake::guests uspshape::the_default_host_matches_windows)
/// - 失敗: 変えうる view — 読むために借りる
pub(crate) fn analysis_of(view: &mut dyn Uniscribe, at: u32) -> Result<u16, Halt> {
    let word = read_unit(view, at)?;
    if word & !(SCRIPT_BITS | NO_GLYPH_INDEX) != 0 {
        return Err(refused(Usp10Case::OtherAnalysis));
    }
    Ok(word)
}

/// 文字の種類 `script` の部分 `units` を、書体 `font` のグリフにする。
///
/// # 契約
/// - 拒む: 測っていない文字と文字の種類、グリフを引けない書体なら `Halt`
/// - 後: 数字の種類で書体が十の数字を持たなければ `None`。他は文字ごとに [`glyph_of`] のグリフと印 @test(sake::guests uspshape::the_default_host_matches_windows)
pub(crate) fn shaped(view: &dyn Uniscribe, font: &Font, units: &[u16], script: u16) -> Result<Option<Shaped>, Halt> {
    let fonts = view.fonts();
    if wants_digits(script) {
        for unit in 0x30..=0x39u16 {
            if shaping::glyph(fonts, font, unit)?.is_none() {
                return Ok(None);
            }
        }
    }
    let blank = shaping::glyph(fonts, font, 0x20)?.absent(Absent::NotFound, 0);
    let mut found = Shaped::default();
    for &unit in units {
        let kind = kind_of(unit).ok_or(refused(Usp10Case::UnmeasuredCharacter))?;
        if !takes(kind, script) {
            return Err(refused(Usp10Case::OtherScript));
        }
        let (glyph, mark) = glyph_of(Letter { unit, kind }, script, Glyphs { own: shaping::glyph(fonts, font, unit)?, blank });
        found.glyphs.push(glyph);
        found.visible.push(mark);
    }
    Ok(Some(found))
}

/// グリフの番号の代わりに文字のまま扱う部分。
///
/// # 契約
/// - 拒む: 測っていない文字と制御文字なら `Refused`
/// - 後: 番号は文字そのもの @test(sake::guests uspshape::the_default_host_matches_windows)
fn unshaped(units: &[u16]) -> Result<Shaped, Halt> {
    let mut visible = Vec::with_capacity(units.len());
    for &unit in units {
        let mark = kind_of(unit).and_then(unshaped_mark).ok_or(refused(Usp10Case::UnmeasuredCharacter))?;
        visible.push(mark);
    }
    Ok(Shaped { glyphs: units.to_vec(), visible })
}

/// ScriptShape: 一つの部分の文字をグリフにする。
///
/// # 契約
/// - 拒む: 読めない引数、[`cached_font`] と [`shaped`] の拒むもの、[`analysis_of`] の拒む SCRIPT_ANALYSIS、書けない出力先なら `Refused`
/// - 後: NULL の引数 (塊を除く) と負の数と 1 より少ない部屋は E_INVALIDARG、0 文字は数に 0 を書いて S_OK で、どちらも最後のエラーを変えない。他は最後のエラーを 0 にして、SCRIPT_CACHE も DC も無ければ E_PENDING、書体に数字が無ければ USP_E_SCRIPT_NOT_IN_FONT、文字より少ない部屋は E_OUTOFMEMORY、NULL の塊は E_FAIL、他は [`shaped`] と一文字ずつの塊を書いて S_OK @test(sake::guests uspshape::the_default_host_matches_windows)
pub fn script_shape(
    view: &mut dyn Uniscribe,
    (dc, cache, text, ShapeChars(count), GlyphRoom(room), analysis, glyphs, clusters, visible, made): (Hdc, WordOut, Va, ShapeChars, GlyphRoom, Va, Va, Va, Va, Va),
) -> Result<Answer, Halt> {
    if [cache.at(), text, analysis, glyphs, visible, made].iter().any(|at| at.get() == 0) || count < 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    if count == 0 {
        write_words(view, made.get(), &[0])?;
        return Ok(Answer::new(S_OK));
    }
    if room <= 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let Some(Held { font, .. }) = cached_font(view, dc.0, cache)? else {
        return Ok(cleared(E_PENDING));
    };
    let units = read_units(view, text.get(), count.cast_unsigned())?;
    let word = analysis_of(view, analysis.get())?;
    let found = if word & NO_GLYPH_INDEX == 0 {
        match shaped(view, &font, &units, word)? {
            Some(found) => found,
            None => return Ok(cleared(NOT_IN_FONT)),
        }
    } else {
        unshaped(&units)?
    };
    if room < count {
        return Ok(cleared(E_OUTOFMEMORY));
    }
    if clusters.get() == 0 {
        return Ok(cleared(E_FAIL));
    }
    let order: Vec<u16> = (0..=u16::MAX).take(units.len()).collect();
    if order.len() != units.len() {
        return Err(refused(Usp10Case::UnmeasuredClusters));
    }
    write_units(view, glyphs.get(), &found.glyphs)?;
    write_units(view, clusters.get(), &order)?;
    write_units(view, visible.get(), &found.visible)?;
    write_words(view, made.get(), &[count.cast_unsigned()])?;
    Ok(cleared(S_OK))
}

/// 置いたグリフの進みと、全部測れたなら並びの三つの幅。
pub(crate) struct Run {
    /// 進み。覚えていないグリフを測る DC が無ければ、その前のグリフまで。
    pub(crate) steps: Vec<i32>,
    /// 進みの和と前と後ろの余白。
    sides: Option<[i32; 3]>,
}

/// SCRIPT_CACHE `cell` のグリフ `glyphs` を、`visible` の印で並べる。
///
/// # 契約
/// - 拒む: [`glyph_sides`] の拒むもの、溢れる幅なら `Halt`
/// - 後: [`Placed`] の進みと三つの幅 @test(sake::guests uspshape::the_default_host_matches_windows)
/// - 失敗: 変えうる view — 途中まで幅を覚えて止まる
pub(crate) fn placed(view: &mut dyn Uniscribe, dc: u32, cell: u32, glyphs: &[u16], visible: &[u16]) -> Result<Run, Halt> {
    let mut found = Placed::default();
    for (glyph, mark) in glyphs.iter().zip(visible) {
        let Some(sides) = glyph_sides(view, dc, cell, *glyph)? else {
            return Ok(Run { steps: found.steps().to_vec(), sides: None });
        };
        if !found.push(sides, *mark) {
            return Err(refused(Usp10Case::TooWide));
        }
    }
    let font = view.own().caches.get(&cell).ok_or_else(|| refused(Usp10Case::UnknownCache))?.font;
    let adds = shaping::kerns(view.fonts(), &font, glyphs)?;
    if !found.kern(&adds) {
        return Err(refused(Usp10Case::TooWide));
    }
    Ok(Run { steps: found.steps().to_vec(), sides: Some(found.sides()) })
}

/// 文字 `units` を書体の送り幅で並べる (fNoGlyphIndex)。
///
/// # 契約
/// - 拒む: gdi32 の拒むもの、溢れる幅なら `Halt`
/// - 後: 進みは文字の送り幅で、余白は 0 @test(sake::guests uspshape::the_default_host_matches_windows)
fn spaced(view: &dyn Uniscribe, font: &Font, units: &[u16]) -> Result<Run, Halt> {
    let mut found = Placed::default();
    for &unit in units {
        if !found.push([0, shaping::width(view.fonts(), font, unit)?, 0], 0) {
            return Err(refused(Usp10Case::TooWide));
        }
    }
    Ok(Run { steps: found.steps().to_vec(), sides: Some(found.sides()) })
}

/// ScriptPlace: グリフの進みと、並び全体の余白。
///
/// # 契約
/// - 拒む: 読めない引数、[`cached_font`] と [`placed`] の拒むもの、[`analysis_of`] の拒む SCRIPT_ANALYSIS、書けない出力先なら `Refused`
/// - 後: NULL の引数 (ずらしと余白を除く) と負の数は E_INVALIDARG、0 個は余白に 0 を書いて S_OK で、どちらも最後のエラーを変えない。他は最後のエラーを 0 にして、SCRIPT_CACHE も DC も無ければ E_PENDING、NULL のずらしは E_FAIL、他は 0 のずらしと進みを書いて、覚えていないグリフを測る DC が無ければその前までで E_PENDING、[`placeable`] でなければ E_FAIL、他は余白 ([`edges`]、NULL なら書かない) も書いて S_OK @test(sake::guests uspshape::the_default_host_matches_windows)
pub fn script_place(
    view: &mut dyn Uniscribe,
    (dc, cache, glyphs, GlyphCount(count), visible, analysis, out, offsets, sides): (Hdc, WordOut, Va, GlyphCount, Va, Va, Va, Va, Va),
) -> Result<Answer, Halt> {
    if [cache.at(), glyphs, visible, analysis, out].iter().any(|at| at.get() == 0) || count < 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    if count == 0 {
        if sides.get() != 0 {
            write_words(view, sides.get(), &[0, 0, 0])?;
        }
        return Ok(Answer::new(S_OK));
    }
    let Some(Held { cell, font }) = cached_font(view, dc.0, cache)? else {
        return Ok(cleared(E_PENDING));
    };
    if offsets.get() == 0 {
        return Ok(cleared(E_FAIL));
    }
    let glyphs = read_units(view, glyphs.get(), count.cast_unsigned())?;
    let visible = read_units(view, visible.get(), count.cast_unsigned())?;
    let word = analysis_of(view, analysis.get())?;
    let found = if word & NO_GLYPH_INDEX == 0 {
        placed(view, dc.0, cell, &glyphs, &visible)?
    } else {
        spaced(view, &font, &glyphs)?
    };
    store_bytes(view, offsets.get(), &vec![0; offsets_len(glyphs.len())])?;
    write_steps(view, out.get(), &found.steps)?;
    let Some(measured) = found.sides else {
        return Ok(cleared(E_PENDING));
    };
    if word & NO_GLYPH_INDEX == 0 && !placeable(script_of(word), &visible) {
        return Ok(cleared(E_FAIL));
    }
    if sides.get() != 0 {
        let height = shaping::height(view.fonts(), &font)?;
        let edges = edges(measured, height).ok_or(refused(Usp10Case::TooWide))?;
        write_steps(view, sides.get(), &edges)?;
    }
    Ok(cleared(S_OK))
}
