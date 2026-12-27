//! 文字をグリフにして置く関数 (ScriptShape・ScriptPlace)。
//!
//! 答えは Windows 実機 (guest/uspshape.golden、guest/uspmarks.golden) で測った。計算は sake-usp10-core。

use sake_num::{Absent, OrAbsent as _};
use sake_usp10_core::places::{offsets_len, script_of};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::Hdc;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::text::font::Font;
use sake_usp10_core::kinds::kind_of;
use sake_usp10_core::place::{Placed, edges, placeable};
use sake_usp10_core::shape::{Glyphs, Letter, glyph_of, takes, unshaped_mark, wants_digits};

use super::Usp10;
use super::cache::{Held, cached_font, glyph_sides};
use super::justify::GlyphCount;
use super::memory::{read_unit, read_units, store_bytes, write_steps, write_units, write_words};
use super::script::{E_INVALIDARG, S_OK, SCRIPT_BITS};
use crate::usp10::cases::Usp10Case;

sake::word_args! {
    i32, u32::cast_signed;
    /// 一つの部分の文字の数。
    ShapeChars,
    /// グリフを書く部屋の数。
    GlyphRoom,
}

/// 実装している関数。
pub static APIS: [Api; 2] = [
    api!(Usp10, "ScriptPlace", script_place),
    api!(Usp10, "ScriptShape", script_shape),
];

/// E_PENDING: SCRIPT_CACHE が空で、DC も無い。
pub(super) const E_PENDING: u32 = 0x8000_000A;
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
pub(super) struct Shaped {
    /// グリフの番号。
    pub(super) glyphs: Vec<u16>,
    /// SCRIPT_VISATTR。
    pub(super) visible: Vec<u16>,
}

/// SCRIPT_ANALYSIS の語。
///
/// # 契約
/// - 拒む: 読めない場所、文字の種類と fNoGlyphIndex の他のビット (右から左・前後の繋がり・論理の順) なら `Unsupported`
/// - 後: 文字の種類と fNoGlyphIndex @test(sake::guests uspshape::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, u32) -> Result<u16, End>)]
pub(super) fn analysis_of(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, at: u32) -> Result<u16, End> {
    let word = read_unit(ctx, api, at)?;
    if word & !(SCRIPT_BITS | NO_GLYPH_INDEX) != 0 {
        return Err(unsupported(api, Usp10Case::OtherAnalysis));
    }
    Ok(word)
}

/// 文字の種類 `script` の部分 `units` を、書体 `font` のグリフにする。
///
/// # 契約
/// - 拒む: 測っていない文字と文字の種類、グリフを引けない書体なら `End`
/// - 後: 数字の種類で書体が十の数字を持たなければ `None`。他は文字ごとに [`glyph_of`] のグリフと印 @test(sake::guests uspshape::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Usp10>, &str, &Font, &[u16], u16) -> Result<Option<Shaped>, End>)]
pub(super) fn shaped(ctx: &Ctx<'_, '_, Usp10>, api: &'static str, font: &Font, units: &[u16], script: u16) -> Result<Option<Shaped>, End> {
    let gdi = ctx.under();
    if wants_digits(script) {
        for unit in 0x30..=0x39u16 {
            if gdi.shaping_glyph(api, font, unit)?.is_none() {
                return Ok(None);
            }
        }
    }
    let blank = gdi.shaping_glyph(api, font, 0x20)?.absent(Absent::NotFound, 0);
    let mut found = Shaped::default();
    for &unit in units {
        let kind = kind_of(unit).ok_or(unsupported(api, Usp10Case::UnmeasuredCharacter))?;
        if !takes(kind, script) {
            return Err(unsupported(api, Usp10Case::OtherScript));
        }
        let (glyph, mark) = glyph_of(Letter { unit, kind }, script, Glyphs { own: gdi.shaping_glyph(api, font, unit)?, blank });
        found.glyphs.push(glyph);
        found.visible.push(mark);
    }
    Ok(Some(found))
}

/// グリフの番号の代わりに文字のまま扱う部分。
///
/// # 契約
/// - 拒む: 測っていない文字と制御文字なら `Unsupported`
/// - 後: 番号は文字そのもの @test(sake::guests uspshape::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&str, &[u16]) -> Result<Shaped, End>)]
fn unshaped(api: &'static str, units: &[u16]) -> Result<Shaped, End> {
    let mut visible = Vec::with_capacity(units.len());
    for &unit in units {
        let mark = kind_of(unit).and_then(unshaped_mark).ok_or(unsupported(api, Usp10Case::UnmeasuredCharacter))?;
        visible.push(mark);
    }
    Ok(Shaped { glyphs: units.to_vec(), visible })
}

/// ScriptShape: 一つの部分の文字をグリフにする。
///
/// # 契約
/// - 拒む: 読めない引数、[`cached_font`] と [`shaped`] の拒むもの、[`analysis_of`] の拒む SCRIPT_ANALYSIS、書けない出力先なら `Unsupported`
/// - 後: NULL の引数 (塊を除く) と負の数と 1 より少ない部屋は E_INVALIDARG、0 文字は数に 0 を書いて S_OK で、どちらも最後のエラーを変えない。他は最後のエラーを 0 にして、SCRIPT_CACHE も DC も無ければ E_PENDING、書体に数字が無ければ USP_E_SCRIPT_NOT_IN_FONT、文字より少ない部屋は E_OUTOFMEMORY、NULL の塊は E_FAIL、他は [`shaped`] と一文字ずつの塊を書いて S_OK @test(sake::guests uspshape::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (Hdc, Va, Va, ShapeChars, GlyphRoom, Va, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn script_shape(
    ctx: &mut Ctx<'_, '_, Usp10>,
    (dc, cache, text, ShapeChars(count), GlyphRoom(room), analysis, glyphs, clusters, visible, made): (Hdc, Va, Va, ShapeChars, GlyphRoom, Va, Va, Va, Va, Va),
) -> Result<Reply, End> {
    const API: &str = "ScriptShape";
    if [cache, text, analysis, glyphs, visible, made].iter().any(|at| at.get() == 0) || count < 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if count == 0 {
        write_words(ctx, API, made.get(), &[0])?;
        return Ok(Reply::Return(S_OK));
    }
    if room <= 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let Some(Held { font, .. }) = cached_font(ctx, API, dc.0, cache.get())? else {
        return ctx.fail(WinError::SUCCESS, E_PENDING);
    };
    let units = read_units(ctx, API, text.get(), count.cast_unsigned())?;
    let word = analysis_of(ctx, API, analysis.get())?;
    let found = if word & NO_GLYPH_INDEX == 0 {
        match shaped(ctx, API, &font, &units, word)? {
            Some(found) => found,
            None => return ctx.fail(WinError::SUCCESS, NOT_IN_FONT),
        }
    } else {
        unshaped(API, &units)?
    };
    if room < count {
        return ctx.fail(WinError::SUCCESS, E_OUTOFMEMORY);
    }
    if clusters.get() == 0 {
        return ctx.fail(WinError::SUCCESS, E_FAIL);
    }
    let order: Vec<u16> = (0..=u16::MAX).take(units.len()).collect();
    if order.len() != units.len() {
        return Err(unsupported(API, Usp10Case::UnmeasuredClusters));
    }
    write_units(ctx, API, glyphs.get(), &found.glyphs)?;
    write_units(ctx, API, clusters.get(), &order)?;
    write_units(ctx, API, visible.get(), &found.visible)?;
    write_words(ctx, API, made.get(), &[count.cast_unsigned()])?;
    ctx.fail(WinError::SUCCESS, S_OK)
}

/// 置いたグリフの進みと、全部測れたなら並びの三つの幅。
pub(super) struct Run {
    /// 進み。覚えていないグリフを測る DC が無ければ、その前のグリフまで。
    pub(super) steps: Vec<i32>,
    /// 進みの和と前と後ろの余白。
    sides: Option<[i32; 3]>,
}

/// SCRIPT_CACHE `cell` のグリフ `glyphs` を、`visible` の印で並べる。
///
/// # 契約
/// - 拒む: [`glyph_sides`] の拒むもの、溢れる幅なら `End`
/// - 後: [`Placed`] の進みと三つの幅 @test(sake::guests uspshape::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで幅を覚えて止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, u32, u32, &[u16], &[u16]) -> Result<Run, End>)]
pub(super) fn placed(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, dc: u32, cell: u32, glyphs: &[u16], visible: &[u16]) -> Result<Run, End> {
    let mut found = Placed::default();
    for (glyph, mark) in glyphs.iter().zip(visible) {
        let Some(sides) = glyph_sides(ctx, api, dc, cell, *glyph)? else {
            return Ok(Run { steps: found.steps().to_vec(), sides: None });
        };
        if !found.push(sides, *mark) {
            return Err(unsupported(api, Usp10Case::TooWide));
        }
    }
    Ok(Run { steps: found.steps().to_vec(), sides: Some(found.sides()) })
}

/// 文字 `units` を書体の送り幅で並べる (fNoGlyphIndex)。
///
/// # 契約
/// - 拒む: gdi32 の拒むもの、溢れる幅なら `End`
/// - 後: 進みは文字の送り幅で、余白は 0 @test(sake::guests uspshape::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Usp10>, &str, &Font, &[u16]) -> Result<Run, End>)]
fn spaced(ctx: &Ctx<'_, '_, Usp10>, api: &'static str, font: &Font, units: &[u16]) -> Result<Run, End> {
    let mut found = Placed::default();
    for &unit in units {
        if !found.push([0, ctx.under().shaping_width(api, font, unit)?, 0], 0) {
            return Err(unsupported(api, Usp10Case::TooWide));
        }
    }
    Ok(Run { steps: found.steps().to_vec(), sides: Some(found.sides()) })
}

/// ScriptPlace: グリフの進みと、並び全体の余白。
///
/// # 契約
/// - 拒む: 読めない引数、[`cached_font`] と [`placed`] の拒むもの、[`analysis_of`] の拒む SCRIPT_ANALYSIS、書けない出力先なら `Unsupported`
/// - 後: NULL の引数 (ずらしと余白を除く) と負の数は E_INVALIDARG、0 個は余白に 0 を書いて S_OK で、どちらも最後のエラーを変えない。他は最後のエラーを 0 にして、SCRIPT_CACHE も DC も無ければ E_PENDING、NULL のずらしは E_FAIL、他は 0 のずらしと進みを書いて、覚えていないグリフを測る DC が無ければその前までで E_PENDING、[`placeable`] でなければ E_FAIL、他は余白 ([`edges`]、NULL なら書かない) も書いて S_OK @test(sake::guests uspshape::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (Hdc, Va, Va, GlyphCount, Va, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn script_place(
    ctx: &mut Ctx<'_, '_, Usp10>,
    (dc, cache, glyphs, GlyphCount(count), visible, analysis, out, offsets, sides): (Hdc, Va, Va, GlyphCount, Va, Va, Va, Va, Va),
) -> Result<Reply, End> {
    const API: &str = "ScriptPlace";
    if [cache, glyphs, visible, analysis, out].iter().any(|at| at.get() == 0) || count < 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if count == 0 {
        if sides.get() != 0 {
            write_words(ctx, API, sides.get(), &[0, 0, 0])?;
        }
        return Ok(Reply::Return(S_OK));
    }
    let Some(Held { cell, font }) = cached_font(ctx, API, dc.0, cache.get())? else {
        return ctx.fail(WinError::SUCCESS, E_PENDING);
    };
    if offsets.get() == 0 {
        return ctx.fail(WinError::SUCCESS, E_FAIL);
    }
    let glyphs = read_units(ctx, API, glyphs.get(), count.cast_unsigned())?;
    let visible = read_units(ctx, API, visible.get(), count.cast_unsigned())?;
    let word = analysis_of(ctx, API, analysis.get())?;
    let found = if word & NO_GLYPH_INDEX == 0 {
        placed(ctx, API, dc.0, cell, &glyphs, &visible)?
    } else {
        spaced(ctx, API, &font, &glyphs)?
    };
    store_bytes(ctx, API, offsets.get(), &vec![0; offsets_len(glyphs.len())])?;
    write_steps(ctx, API, out.get(), &found.steps)?;
    let Some(measured) = found.sides else {
        return ctx.fail(WinError::SUCCESS, E_PENDING);
    };
    if word & NO_GLYPH_INDEX == 0 && !placeable(script_of(word), &visible) {
        return ctx.fail(WinError::SUCCESS, E_FAIL);
    }
    if sides.get() != 0 {
        let height = ctx.under().shaping_height(API, &font)?;
        let edges = edges(measured, height).ok_or(unsupported(API, Usp10Case::TooWide))?;
        write_steps(ctx, API, sides.get(), &edges)?;
    }
    ctx.fail(WinError::SUCCESS, S_OK)
}
