//! グリフの列の描画 (ScriptTextOut) と、測った文字列の描画 (ScriptStringOut)。
//!
//! 答えと画素は Windows 実機 (guest/uspdraw.golden と guest/uspdrawp.golden) で測った。部分のまとめ方と、選んだ文字の範囲は
//! `sake-usp10-core` にある。

use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::args::Hdc;
use sake_winapi::args::Coord;
use sake_winapi::args::Flags;
use sake_winapi::args::Number;
use sake_winapi::args::Bool32;
use sake_winapi::step::Answer;
use sake_winapi::step::Halt;
use sake_gdi32_core::surface::Area;
use sake_gdi32_core::textdraw::Behind;
use sake_gdi32_core::textdraw::Frame;
use crate::Line;
use sake_gdi32_core::fonttables::Reshaped;
use sake_gdi32_core::fonttables::reshaped;
use sake_gdi32_core::shaping;
use crate::cases::Usp10Case;
use crate::Uniscribe;
use crate::refused;
use crate::cleared;
use sake_usp10_core::places::{Selection as Columns, advanced, coordinates, total};
use crate::cache::cached_font;
use crate::memory::{read_steps, read_units};
use crate::script::{E_INVALIDARG, S_OK};
use crate::shape::{GlyphRoom, analysis_of};
use crate::strings::{E_FAIL, Run, StringHandle, run_of};
use sake_usp10_core::draw::lines_of;
use sake_usp10_core::string::{Outside, chosen};

sake_winapi::word_args! {
    i32, u32::cast_signed;
    /// ScriptStringOut の選ぶ範囲の端の文字の番号。
    Selection,
}
sake_winapi::portable_low!(Selection);

/// ETO_OPAQUE: 矩形を背景の色で塗る。
const OPAQUE: u32 = 2;
/// ETO_CLIPPED: 矩形で切る。
const CLIPPED: u32 = 4;
/// SCRIPT_ANALYSIS の fNoGlyphIndex。
const NO_GLYPH_INDEX: u16 = 0x8000;

/// 描く範囲の矩形と選択肢を読む。
///
/// # 契約
/// - 拒む: ETO_OPAQUE と ETO_CLIPPED の他の選択肢、矩形の要る選択肢の NULL の矩形、辺の順の逆な矩形、読めない矩形なら `Refused`
/// - 後: 塗る矩形と切る矩形 @test(sake::guests uspdraw::the_default_host_matches_windows)
/// - 失敗: 変えうる view — 読むために借りる
fn frame_of(view: &mut dyn Uniscribe, options: u32, rect: u32) -> Result<Frame, Halt> {
    if options & !(OPAQUE | CLIPPED) != 0 || options != 0 && rect == 0 {
        return Err(refused(Usp10Case::OtherDrawOptions));
    }
    if options == 0 {
        return Ok(Frame::default());
    }
    let sides = read_steps(view, rect, 4)?;
    let [left, top, right, bottom] = sides.as_slice() else {
        return Err(refused(Usp10Case::OtherDrawOptions));
    };
    let area = Area { left: i64::from(*left), top: i64::from(*top), right: i64::from(*right), bottom: i64::from(*bottom) };
    if area.left > area.right || area.top > area.bottom {
        return Err(refused(Usp10Case::OtherDrawOptions));
    }
    Ok(Frame { opaque: (options & OPAQUE != 0).then_some(area), clip: (options & CLIPPED != 0).then_some(area), ..Frame::default() })
}

/// ScriptTextOut: グリフの列を描く。
///
/// # 契約
/// - 拒む: 読めない引数、[`cached_font`] と [`frame_of`] と [`analysis_of`] の拒むもの、文字のまま扱う部分、SCRIPT_CACHE と違うフォントの DC、0 でないずらし、描けないグリフなら `Halt`
/// - 後: NULL の DC・SCRIPT_CACHE・SCRIPT_ANALYSIS・グリフ・進みは E_INVALIDARG で最後のエラーを変えない。他は最後のエラーを 0 にして、0 個のグリフは E_FAIL、他は進み (割り振った進みがあればそれ) で描いて S_OK @test(sake::guests uspdraw::the_default_host_matches_windows) @test(sake::guests uspdrawp::the_default_host_matches_windows)
/// - 失敗: 変えうる view — 描きかけで止まることがある
pub fn script_text_out(
    view: &mut dyn Uniscribe,
    (dc, cache, x, y, Flags(options), rect, analysis, _reserved, _zero, glyphs, GlyphRoom(count), steps, justified, offsets): (Hdc, WordOut, Coord, Coord, Flags, Va, Va, Va, Number, Va, GlyphRoom, Va, Va, Va),
) -> Result<Answer, Halt> {
    if dc.0 == 0 || [cache.at(), analysis, glyphs, steps].iter().any(|at| at.get() == 0) || count < 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    if count == 0 {
        return Ok(cleared(E_FAIL));
    }
    let count = count.cast_unsigned();
    let held = cached_font(view, dc.0, cache)?;
    if held.is_none() || held.map(|held| held.font) != shaping::font(view.fonts(), dc.0) {
        return Err(refused(Usp10Case::OtherCacheFont));
    }
    if analysis_of(view, analysis.get())? & NO_GLYPH_INDEX != 0 {
        return Err(refused(Usp10Case::OtherAnalysis));
    }
    let frame = frame_of(view, options, rect.get())?;
    let glyphs = read_units(view, glyphs.get(), count)?;
    let steps = read_steps(view, if justified.get() == 0 { steps.get() } else { justified.get() }, count)?;
    if offsets.get() != 0 {
        let pairs = coordinates(count).ok_or(refused(Usp10Case::TooWide))?;
        if read_steps(view, offsets.get(), pairs)?.iter().any(|step| *step != 0) {
            return Err(refused(Usp10Case::MovedGlyphs));
        }
    }
    view.draw(Line { dc, at: (x, y), glyphs, steps, frame })?;
    Ok(cleared(S_OK))
}

/// 文字列の部分を前から描く。部分が二つ以上なら、文字の後ろは一行の矩形にする。
///
/// # 契約
/// - 拒む: 溢れる幅と、部分が二つ以上で書体の表を引けないフォントと、描けないグリフなら `Halt`
/// - 後: [`lines_of`] の並びの中で重なる字の濃さは足し合わせ、前の並びに重なる字は描いた色の上に混ぜる描画。渡した矩形と文字の後ろは最初の並びの前に塗り (部分が無くても塗る)、部分が二つ以上なら文字の後ろは一行の矩形 ([`Behind::Row`]) だけ @test(sake::guests uspjoin::the_default_host_matches_windows) @test(sake::guests uspgroup::the_default_host_matches_windows) @test(sake::guests uspdraw::the_default_host_matches_windows) @test(sake::guests uspdrawp::the_default_host_matches_windows)
/// - 失敗: 変えうる view — 描きかけで止まることがある
fn parts_drawn(view: &mut dyn Uniscribe, run: &Run, (x, y): (i32, i32), mut frame: Frame) -> Result<(), Halt> {
    let too_wide = || refused(Usp10Case::TooWide);
    let reshaped = if run.parts.len() > 1 {
        frame.behind = Behind::Row(total(&run.widths).ok_or_else(too_wide)?);
        reshaped(view.fonts(), run.dc)?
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
        view.draw(Line { dc: Hdc(run.dc), at: (Coord(left), Coord(y)), glyphs, steps: steps.to_vec(), frame })?;
        left = advanced(left, steps).ok_or_else(too_wide)?;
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
fn chosen_area(run: &Run, (x, y): (i32, i32), (first, last): (i32, i32), given: Option<Area>) -> Result<Option<Area>, Halt> {
    let columns = chosen(&run.spans(), &run.widths, first..last).map_err(|Outside| refused(Usp10Case::TooWide))?;
    let Some((start, end)) = columns else {
        return Ok(None);
    };
    let [left, top, right, bottom] = Columns { origin: [x, y], height: run.height, columns: [start, end] }.edges();
    let mut area = Area { left, top, right, bottom };
    if let Some(given) = given {
        (area.top, area.bottom) = (given.top, given.bottom);
        (area.left, area.right) = (area.left.max(given.left), area.right.min(given.right));
    }
    Ok(Some(area))
}

/// ScriptStringOut: 測った文字列を描く。
///
/// # 契約
/// - 拒む: 作っていない結果とグリフの無い結果、[`frame_of`] と [`chosen_area`] の拒むもの、描けないグリフなら `Halt`
/// - 後: NULL の結果は E_INVALIDARG で最後のエラーを変えない。他は部分ごとに前から描き、`first` から `last` の前までの選んだ文字があれば、[`chosen_area`] を COLOR_HIGHLIGHT で塗って文字列の全体をその中だけに COLOR_HIGHLIGHTTEXT (`disabled` なら DC の文字の色) で描き直し、最後のエラーを 0 にして S_OK @test(sake::guests uspdraw::the_default_host_matches_windows) @test(sake::guests uspdrawp::the_default_host_matches_windows)
/// - 失敗: 変えうる view — 描きかけで止まることがある
pub fn script_string_out(
    view: &mut dyn Uniscribe,
    (StringHandle(string), x, y, Flags(options), rect, Selection(first), Selection(last), disabled): (StringHandle, Coord, Coord, Flags, Va, Selection, Selection, Bool32),
) -> Result<Answer, Halt> {
    if string == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let run = run_of(view, string)?.clone();
    let at = (x.0, y.0);
    let frame = frame_of(view, options, rect.get())?;
    let area = chosen_area(&run, at, (first, last), frame.opaque.or(frame.clip))?;
    parts_drawn(view, &run, at, frame)?;
    if area.is_some() {
        let colors = view.selected();
        let ink = (disabled.0 == 0).then_some(colors.ink);
        parts_drawn(view, &run, at, Frame { opaque: area, clip: area, ink, ground: Some(colors.ground), ..Frame::default() })?;
    }
    Ok(cleared(S_OK))
}
