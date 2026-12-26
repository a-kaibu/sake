//! グリフの列の描画 (ScriptTextOut) と、測った文字列の描画 (ScriptStringOut)。
//!
//! 答えと画素は Windows 実機 (guest/uspdraw.golden と guest/uspdrawp.golden) で測った。部分のまとめ方と、選んだ文字の範囲は
//! `sake-usp10-core` にある。

use super::Usp10;
use super::cache::cached_font;
use super::cases::Usp10Case;
use super::memory::{read_steps, read_units};
use super::script::{E_INVALIDARG, S_OK};
use super::shape::{GlyphRoom, analysis_of};
use super::strings::{E_FAIL, Run, StringHandle, run_of};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Bool32, Coord, Flags, Hdc, Number};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::Gdi;
use sake_gdi32::surface::Area;
use sake_gdi32::text::shaping::{Behind, Frame, Reshaped, glyph_run};
use sake_usp10_core::draw::lines_of;
use sake_usp10_core::string::chosen;
use sake_user32::syscolor::system_color;

sake::word_args! {
    i32, u32::cast_signed;
    /// ScriptStringOut の選ぶ範囲の端の文字の番号。
    Selection,
}

/// 実装している関数。
pub static APIS: [Api; 2] = [
    api!(Usp10, "ScriptStringOut", script_string_out),
    api!(Usp10, "ScriptTextOut", script_text_out),
];

/// ETO_OPAQUE: 矩形を背景の色で塗る。
const OPAQUE: u32 = 2;
/// ETO_CLIPPED: 矩形で切る。
const CLIPPED: u32 = 4;
/// SCRIPT_ANALYSIS の fNoGlyphIndex。
const NO_GLYPH_INDEX: u16 = 0x8000;
/// 選んだ文字の背景の色 (COLOR_HIGHLIGHT)。
const HIGHLIGHT: u8 = 13;
/// 選んだ文字の色 (COLOR_HIGHLIGHTTEXT)。
const HIGHLIGHT_TEXT: u8 = 14;

/// 描く範囲の矩形と選択肢を読む。
///
/// # 契約
/// - 拒む: ETO_OPAQUE と ETO_CLIPPED の他の選択肢、矩形の要る選択肢の NULL の矩形、辺の順の逆な矩形、読めない矩形なら `Unsupported`
/// - 後: 塗る矩形と切る矩形 @test(sake::guests uspdraw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (外なら断る)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, u32, u32) -> Result<Frame, End>)]
fn frame_of(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, options: u32, rect: u32) -> Result<Frame, End> {
    if options & !(OPAQUE | CLIPPED) != 0 || options != 0 && rect == 0 {
        return Err(unsupported(api, Usp10Case::OtherDrawOptions));
    }
    if options == 0 {
        return Ok(Frame::default());
    }
    let sides = read_steps(ctx, api, rect, 4)?;
    let [left, top, right, bottom] = sides.as_slice() else {
        return Err(unsupported(api, Usp10Case::OtherDrawOptions));
    };
    let area = Area { left: i64::from(*left), top: i64::from(*top), right: i64::from(*right), bottom: i64::from(*bottom) };
    if area.left > area.right || area.top > area.bottom {
        return Err(unsupported(api, Usp10Case::OtherDrawOptions));
    }
    Ok(Frame { opaque: (options & OPAQUE != 0).then_some(area), clip: (options & CLIPPED != 0).then_some(area), ..Frame::default() })
}

/// ScriptTextOut: グリフの列を描く。
///
/// # 契約
/// - 拒む: 読めない引数、[`cached_font`] と [`frame_of`] と [`analysis_of`] の拒むもの、文字のまま扱う部分、SCRIPT_CACHE と違うフォントの DC、0 でないずらし、描けないグリフなら `End`
/// - 後: NULL の DC・SCRIPT_CACHE・SCRIPT_ANALYSIS・グリフ・進みは E_INVALIDARG で最後のエラーを変えない。他は最後のエラーを 0 にして、0 個のグリフは E_FAIL、他は進み (割り振った進みがあればそれ) で描いて S_OK @test(sake::guests uspdraw::the_default_host_matches_windows) @test(sake::guests uspdrawp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描きかけで止まることがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (Hdc, Va, Coord, Coord, Flags, Va, Va, Va, Number, Va, GlyphRoom, Va, Va, Va)) -> Result<Reply, End>)]
fn script_text_out(
    ctx: &mut Ctx<'_, '_, Usp10>,
    (dc, cache, x, y, Flags(options), rect, analysis, _reserved, _zero, glyphs, GlyphRoom(count), steps, justified, offsets): (Hdc, Va, Coord, Coord, Flags, Va, Va, Va, Number, Va, GlyphRoom, Va, Va, Va),
) -> Result<Reply, End> {
    const API: &str = "ScriptTextOut";
    if dc.0 == 0 || [cache, analysis, glyphs, steps].iter().any(|at| at.get() == 0) || count < 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if count == 0 {
        return ctx.fail(WinError::SUCCESS, E_FAIL);
    }
    let count = count.cast_unsigned();
    let held = cached_font(ctx, API, dc.0, cache.get())?;
    if held.is_none() || held.map(|held| held.font) != ctx.under().shaping_font(dc.0) {
        return Err(unsupported(API, Usp10Case::OtherCacheFont));
    }
    if analysis_of(ctx, API, analysis.get())? & NO_GLYPH_INDEX != 0 {
        return Err(unsupported(API, Usp10Case::OtherAnalysis));
    }
    let frame = frame_of(ctx, API, options, rect.get())?;
    let glyphs = read_units(ctx, API, glyphs.get(), count)?;
    let steps = read_steps(ctx, API, if justified.get() == 0 { steps.get() } else { justified.get() }, count)?;
    if offsets.get() != 0 {
        let pairs = count.checked_mul(2).ok_or(unsupported(API, Usp10Case::TooWide))?;
        if read_steps(ctx, API, offsets.get(), pairs)?.iter().any(|step| *step != 0) {
            return Err(unsupported(API, Usp10Case::MovedGlyphs));
        }
    }
    glyph_run(&mut ctx.on::<Gdi>(), API, dc, (x, y), (glyphs, steps), frame)?;
    ctx.fail(WinError::SUCCESS, S_OK)
}

/// 文字列の部分を前から描く。部分が二つ以上なら、文字の後ろは一行の矩形にする。
///
/// # 契約
/// - 拒む: 溢れる幅と、部分が二つ以上で書体の表を引けないフォントと、描けないグリフなら `End`
/// - 後: [`lines_of`] の並びの中で重なる字の濃さは足し合わせ、前の並びに重なる字は描いた色の上に混ぜる描画。渡した矩形と文字の後ろは最初の並びの前に塗り (部分が無くても塗る)、部分が二つ以上なら文字の後ろは一行の矩形 ([`Behind::Row`]) だけ @test(sake::guests uspjoin::the_default_host_matches_windows) @test(sake::guests uspgroup::the_default_host_matches_windows) @test(sake::guests uspdraw::the_default_host_matches_windows) @test(sake::guests uspdrawp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描きかけで止まることがある
///
/// 篩型で絞らない: 座標はどの値でも (描くだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, &Run, (i32, i32), Frame) -> Result<(), End>)]
fn parts_drawn(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, run: &Run, (x, y): (i32, i32), mut frame: Frame) -> Result<(), End> {
    let too_wide = || unsupported(api, Usp10Case::TooWide);
    let summed = |steps: &[i32]| steps.iter().try_fold(0i32, |sum, step| sum.checked_add(*step));
    let reshaped = if run.parts.len() > 1 {
        frame.behind = Behind::Row(summed(&run.widths).ok_or_else(too_wide)?);
        ctx.under().reshaped(api, Hdc(run.dc))?
    } else {
        Reshaped::Every
    };
    let tags = match &reshaped {
        Reshaped::Every => None,
        Reshaped::Listed(tags) => Some(tags.as_slice()),
    };
    let mut rest = run.widths.as_slice();
    let mut left = x;
    for glyphs in lines_of(run.parts.iter().map(|part| (part.script, part.glyphs.as_slice())), tags) {
        let (steps, after) = rest.split_at_checked(glyphs.len()).ok_or_else(too_wide)?;
        glyph_run(&mut ctx.on::<Gdi>(), api, Hdc(run.dc), (Coord(left), Coord(y)), (glyphs, steps.to_vec()), frame)?;
        left = summed(steps).and_then(|wide| left.checked_add(wide)).ok_or_else(too_wide)?;
        frame = Frame { opaque: None, behind: Behind::Nothing, ..frame };
        rest = after;
    }
    Ok(())
}

/// 選んだ文字 `first` から `last` の前までの背景の矩形。
///
/// # 契約
/// - 拒む: 残した文字の外の番号と、溢れる位置なら `TooWide`
/// - 後: 横は [`chosen`] の範囲、縦は渡した矩形があればその縦、無ければ行の高さ。横は渡した矩形の内に収める。選んだ文字が無ければ `None` @test(sake::guests uspdraw::the_default_host_matches_windows) @test(sake::guests uspdrawp::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号と座標はどの値でも (外なら断る)
#[flux_rs::spec(fn(&str, &Run, (i32, i32), (i32, i32), Option<Area>) -> Result<Option<Area>, End>)]
fn chosen_area(api: &'static str, run: &Run, (x, y): (i32, i32), (first, last): (i32, i32), given: Option<Area>) -> Result<Option<Area>, End> {
    let columns = chosen(&run.spans(), &run.widths, first, last).ok_or(unsupported(api, Usp10Case::TooWide))?;
    let Some((start, end)) = columns else {
        return Ok(None);
    };
    let (left, top) = (i64::from(x), i64::from(y));
    let mut area = Area { left: left.saturating_add(start), top, right: left.saturating_add(end), bottom: top.saturating_add(i64::from(run.height)) };
    if let Some(given) = given {
        (area.top, area.bottom) = (given.top, given.bottom);
        (area.left, area.right) = (area.left.max(given.left), area.right.min(given.right));
    }
    Ok(Some(area))
}

/// ScriptStringOut: 測った文字列を描く。
///
/// # 契約
/// - 拒む: 作っていない結果とグリフの無い結果、[`frame_of`] と [`chosen_area`] の拒むもの、描けないグリフなら `End`
/// - 後: NULL の結果は E_INVALIDARG で最後のエラーを変えない。他は部分ごとに前から描き、`first` から `last` の前までの選んだ文字があれば、[`chosen_area`] を COLOR_HIGHLIGHT で塗って文字列の全体をその中だけに COLOR_HIGHLIGHTTEXT (`disabled` なら DC の文字の色) で描き直し、最後のエラーを 0 にして S_OK @test(sake::guests uspdraw::the_default_host_matches_windows) @test(sake::guests uspdrawp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描きかけで止まることがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (StringHandle, Coord, Coord, Flags, Va, Selection, Selection, Bool32)) -> Result<Reply, End>)]
fn script_string_out(
    ctx: &mut Ctx<'_, '_, Usp10>,
    (StringHandle(string), x, y, Flags(options), rect, Selection(first), Selection(last), disabled): (StringHandle, Coord, Coord, Flags, Va, Selection, Selection, Bool32),
) -> Result<Reply, End> {
    const API: &str = "ScriptStringOut";
    if string == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let run = run_of(ctx, API, string)?.clone();
    let at = (x.0, y.0);
    let frame = frame_of(ctx, API, options, rect.get())?;
    let area = chosen_area(API, &run, at, (first, last), frame.opaque.or(frame.clip))?;
    parts_drawn(ctx, API, &run, at, frame)?;
    if area.is_some() {
        let ink = (disabled.0 == 0).then_some(system_color(HIGHLIGHT_TEXT));
        parts_drawn(ctx, API, &run, at, Frame { opaque: area, clip: area, ink, ground: Some(system_color(HIGHLIGHT)), ..Frame::default() })?;
    }
    ctx.fail(WinError::SUCCESS, S_OK)
}
