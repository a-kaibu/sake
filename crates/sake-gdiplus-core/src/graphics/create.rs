//! DC・ウィンドウ・絵から描く先を作る関数。測った出力は guest/gdipgfx.golden。

use sake_gdiplus_rules::brush::Image;
use sake_gdiplus_rules::clip::{self, Area};
use sake_gdiplus_rules::graphics::{Graphics, Target};
use sake_gdiplus_rules::status::Status;
use sake_ordered::BTreeMap;
use sake_winapi::args::{GpImage, Hdc, Hwnd};
use sake_winapi::device::{DeviceContexts, Windowing};
use sake_winapi::error::WinError;
use sake_winapi::portable::HandleOut;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt};

use crate::image::calls::{keyed, resolution_of};
use crate::image::sheets::Sheets;
use crate::objects::{Shelf, answer, give_nothing_to, give_to, refused};

#[cfg(test)]
mod tests;

/// 描く先を作る関数の借りる状態。
pub struct State<'a> {
    /// GDI+ が起きているか。
    pub running: bool,
    /// これまでに渡した物の数。
    pub made: &'a mut u32,
    /// 描く先の表。
    pub graphics: &'a mut BTreeMap<u32, Graphics>,
    /// 絵の表。
    pub images: &'a BTreeMap<u32, Image>,
    /// 絵の画素の表。
    pub sheets: &'a Sheets,
    /// GDI の DC。
    pub dcs: &'a dyn DeviceContexts,
    /// ウィンドウ。
    pub windows: &'a dyn Windowing,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 描く先 `made` のポインタを渡す。
fn hand(mut state: State<'_>, made: Graphics, out: HandleOut) -> Result<Answer, Halt> {
    give_to(Shelf { made: state.made, table: state.graphics }, &mut state.guest, made, out)
}

/// 描く先を作れない: NULL を書いて OutOfMemory。`error` があれば最後のエラーをその値にする。
fn none(state: &mut State<'_>, out: HandleOut, error: Option<WinError>) -> Result<Answer, Halt> {
    let mut answered = give_nothing_to(&mut state.guest, Status::OutOfMemory, out)?;
    answered.error = error;
    Ok(answered)
}

/// `GdipCreateFromHDC(DC, 出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter。DC でなければ NULL を書いて OutOfMemory で、GDI のハンドルでもなければ
///   (NULL も) 最後のエラーは ERROR_INVALID_HANDLE。他は DC の切り抜きを持つ始めの設定の描く先のポインタを書いて Ok @test(sake_gdiplus_core::graphics::create::tests::a_graphics_is_made_from_what_can_be_drawn_on)
pub fn create_from_dc(mut state: State<'_>, (dc, out): (Hdc, HandleOut)) -> Result<Answer, Halt> {
    if let Some(status) = refused(state.running, &[out.at()]) {
        return Ok(answer(status));
    }
    match state.dcs.is_dc(dc.0) {
        Some(true) => {
            let mut made = Graphics::on(Target::Dc(dc.0));
            made.device = match state.dcs.program_clip(dc.0) {
                Some(rects) => clip::covering(&rects),
                None => Area::everything(),
            };
            hand(state, made, out)
        }
        Some(false) => none(&mut state, out, None),
        None => none(&mut state, out, Some(WinError::INVALID_HANDLE)),
    }
}

/// `GdipCreateFromHWND(ウィンドウ, 出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`、表に無いが Windows では本当のウィンドウである番号は扱わない、書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter。無いウィンドウなら NULL を書いて OutOfMemory で、最後のエラーは
///   ERROR_INVALID_WINDOW_HANDLE。他 (NULL なら画面) は始めの設定の描く先のポインタを書いて Ok @test(sake_gdiplus_core::graphics::create::tests::a_graphics_is_made_from_what_can_be_drawn_on)
pub fn create_from_window(mut state: State<'_>, (window, out): (Hwnd, HandleOut)) -> Result<Answer, Halt> {
    if let Some(status) = refused(state.running, &[out.at()]) {
        return Ok(answer(status));
    }
    let absent = match window.0 {
        0 => None,
        handle => state.windows.absence(handle).map_err(Halt::Refused)?,
    };
    match absent {
        None => hand(state, Graphics::on(Target::Window(window.0)), out),
        Some(error) => none(&mut state, out, Some(error)),
    }
}

/// `GdipGetImageGraphicsContext(絵, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 絵か出力先が NULL なら InvalidParameter で出力先に触れない。描けない色の並びなら NULL を書いて OutOfMemory、他は始めの設定の描く先のポインタを
///   書いて Ok。絵を貸し出していても、描く先が既にあってもよい @test(sake_gdiplus_core::graphics::create::tests::a_graphics_is_made_from_what_can_be_drawn_on)
pub fn get_image_graphics_context(mut state: State<'_>, (image, out): (GpImage, HandleOut)) -> Result<Answer, Halt> {
    if out.at().get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    match keyed(state.images, state.sheets, image.0)? {
        Ok((_, sheet)) if sheet.plane.format.paints() => {
            let mut graphics = Graphics::on(Target::Image(image.0));
            graphics.dpi = match resolution_of(state.images, state.sheets, image.0)? {
                Ok(resolution) => resolution,
                Err(status) => return Ok(answer(status)),
            };
            hand(state, graphics, out)
        }
        Ok(_) => none(&mut state, out, None),
        Err(status) => Ok(answer(status)),
    }
}
