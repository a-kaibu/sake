//! フォントを作る・写す・消す・尋ねる関数。測った出力は guest/gdipfont.golden。

use crate::font::tables::use_cells;
use sake_gdiplus_rules::font::cells::Cells;
use sake_gdiplus_rules::status::Status;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_vector::real::Real;
use sake_winapi::device::DeviceContexts;
use sake_winapi::args::{EnumNumber, Flags, GpFamily, GpFont, GpGraphics};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::GdiplusCase;
use crate::font::tables::Tables;
use crate::font::typeface::Font;
use sake_gdiplus_rules::graphics::Graphics;
use crate::objects::{Shelf, answer, give, held, refused};

#[cfg(test)]
pub(super) mod tests;

/// フォントの関数の借りる状態。
pub struct State<'a> {
    /// GDI+ が起きているか。
    pub running: bool,
    /// 族と集まりの表。
    pub tables: Tables<'a>,
    /// フォントの表。
    pub fonts: &'a mut BTreeMap<u32, Font>,
    /// 描く先の表。
    pub graphics: &'a BTreeMap<u32, Graphics>,
    /// GDI の物なら、DC か。GDI に無ければ `None`。
    pub dcs: &'a dyn DeviceContexts,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// `value` を `out` へ書いて Ok。`error` があれば最後のエラーをその値にする。
fn tell(guest: &mut Guest<'_>, value: u32, out: Va, error: Option<WinError>) -> Result<Answer, Halt> {
    guest.write(out, &value.to_le_bytes())?;
    let mut told = answer(Status::Ok);
    told.error = error;
    Ok(told)
}

/// 出力先 `out` へ書く関数の、フォント `handle`。
pub(super) fn font_for(fonts: &BTreeMap<u32, Font>, handle: u32, out: Va) -> Result<Result<Font, Status>, Halt> {
    if out.get() == 0 {
        return Ok(Err(Status::InvalidParameter));
    }
    Ok(held(fonts, handle)?.copied())
}

/// フォント `handle` の一つの値を `out` へ書く。
fn tell_font(mut state: State<'_>, (handle, out): (GpFont, Va), ask: fn(&Font) -> u32) -> Result<Answer, Halt> {
    match font_for(state.fonts, handle.0, out)? {
        Ok(font) => tell(&mut state.guest, ask(&font), out, None),
        Err(status) => Ok(answer(status)),
    }
}

/// フォント `handle` とその族の寸法と、最後のエラーに入れる値。
fn cells_of(state: &mut State<'_>, handle: u32, out: Va) -> Result<Result<(Font, Cells, Option<WinError>), Status>, Halt> {
    let font = match font_for(state.fonts, handle, out)? {
        Ok(font) => font,
        Err(status) => return Ok(Err(status)),
    };
    Ok(use_cells(state.tables.families, font.family)?.map(|(cells, error)| (font, cells, error)))
}

/// `GdipCloneFont(フォント, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、番号が尽きれば `ObjectsRunOut`
/// - 後: フォントか出力先が NULL なら InvalidParameter、他は写しのポインタを書いて Ok @test(sake_gdiplus_core::font::typeface::calls::tests::a_font_answers_what_it_was_made_with)
pub fn clone_font(mut state: State<'_>, (font, out): (GpFont, Va)) -> Result<Answer, Halt> {
    match font_for(state.fonts, font.0, out)? {
        Ok(font) => give(Shelf { made: state.tables.made, table: state.fonts }, &mut state.guest, font, out),
        Err(status) => Ok(answer(status)),
    }
}

/// `GdipCreateFont(族, 大きさ, 書式, 単位, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、番号が尽きれば `ObjectsRunOut`
/// - 後: 起きていなければ GdiplusNotInitialized、族か出力先が NULL か、大きさか単位が使えなければ InvalidParameter で出力先に触れない。
///   他は族を借りないフォントのポインタを書いて Ok @test(sake_gdiplus_core::font::typeface::calls::tests::a_font_answers_what_it_was_made_with)
pub fn create_font(mut state: State<'_>, (family, size, style, unit, out): (GpFamily, Real, Flags, EnumNumber, Va)) -> Result<Answer, Halt> {
    if let Some(status) = refused(state.running, &[out]) {
        return Ok(answer(status));
    }
    let Some(font) = Font::of(family.0, size, style.0, unit.0) else { return Ok(answer(Status::InvalidParameter)) };
    let error = match use_cells(state.tables.families, family.0)? {
        Ok((_, error)) => error,
        Err(status) => return Ok(answer(status)),
    };
    let mut given = give(Shelf { made: state.tables.made, table: state.fonts }, &mut state.guest, font, out)?;
    given.error = error;
    Ok(given)
}

/// `GdipDeleteFont(フォント)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: フォントが NULL なら InvalidParameter、他は消して Ok @test(sake_gdiplus_core::font::typeface::calls::tests::a_font_answers_what_it_was_made_with)
pub fn delete_font(state: State<'_>, (font,): (GpFont,)) -> Result<Answer, Halt> {
    if let Err(status) = held(state.fonts, font.0)? {
        return Ok(answer(status));
    }
    state.fonts.remove(&font.0);
    Ok(answer(Status::Ok))
}

/// `GdipGetFamily(フォント, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: フォントか出力先が NULL なら InvalidParameter、他は族のポインタ (借りは増えない) を書いて Ok @test(sake_gdiplus_core::font::typeface::calls::tests::a_font_answers_what_it_was_made_with)
pub fn get_family(state: State<'_>, args: (GpFont, Va)) -> Result<Answer, Halt> {
    tell_font(state, args, |font| font.family)
}

/// `GdipGetFontSize(フォント, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: フォントか出力先が NULL なら InvalidParameter、他は大きさを書いて Ok @test(sake_gdiplus_core::font::typeface::calls::tests::a_font_answers_what_it_was_made_with)
pub fn get_font_size(state: State<'_>, args: (GpFont, Va)) -> Result<Answer, Halt> {
    tell_font(state, args, |font| font.size.bits())
}

/// `GdipGetFontStyle(フォント, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: フォントか出力先が NULL なら InvalidParameter、他は書式を書いて Ok @test(sake_gdiplus_core::font::typeface::calls::tests::a_font_answers_what_it_was_made_with)
pub fn get_font_style(state: State<'_>, args: (GpFont, Va)) -> Result<Answer, Halt> {
    tell_font(state, args, |font| font.style)
}

/// `GdipGetFontUnit(フォント, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: フォントか出力先が NULL なら InvalidParameter、他は単位を書いて Ok @test(sake_gdiplus_core::font::typeface::calls::tests::a_font_answers_what_it_was_made_with)
pub fn get_font_unit(state: State<'_>, args: (GpFont, Va)) -> Result<Answer, Halt> {
    tell_font(state, args, |font| font.unit)
}

/// `GdipGetFontHeight(フォント, 描く先, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、World と Pixel の他の単位で描く先が NULL なら `NullGraphics` (Windows は落ちる)
/// - 後: フォントか出力先が NULL なら InvalidParameter。他は、描く先の長さの単位での行の高さを書いて Ok。World と Pixel の単位は描く先によらない @test(sake_gdiplus_core::font::typeface::calls::tests::a_font_answers_what_it_was_made_with)
pub fn get_font_height(mut state: State<'_>, (font, graphics, out): (GpFont, GpGraphics, Va)) -> Result<Answer, Halt> {
    let (font, cells, error) = match cells_of(&mut state, font.0, out)? {
        Ok(found) => found,
        Err(status) => return Ok(answer(status)),
    };
    let dots = if font.length().per_inch().is_none() {
        Real::ONE
    } else {
        let Ok(graphics) = held(state.graphics, graphics.0)? else { return Err(Halt::Refused(GdiplusCase::NullGraphics.into())) };
        if !graphics.converts(font.unit) {
            return Err(Halt::Refused(GdiplusCase::ImageDpi.into()));
        }
        graphics.page.dots()
    };
    tell(&mut state.guest, cells.height(font.sized(dots)).bits(), out, error)
}

/// `GdipGetFontHeightGivenDPI(フォント, 一インチの画素の数, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: フォントか出力先が NULL なら InvalidParameter。他は画素の行の高さを書いて Ok。World と Pixel の単位は一インチの画素の数によらない @test(sake_gdiplus_core::font::typeface::calls::tests::a_font_answers_what_it_was_made_with)
pub fn get_font_height_given_dpi(mut state: State<'_>, (font, dpi, out): (GpFont, Real, Va)) -> Result<Answer, Halt> {
    let (font, cells, error) = match cells_of(&mut state, font.0, out)? {
        Ok(found) => found,
        Err(status) => return Ok(answer(status)),
    };
    let size = font.length().pixels(dpi).absent(Absent::NotFound, font.size);
    tell(&mut state.guest, cells.height(size).bits(), out, error)
}
