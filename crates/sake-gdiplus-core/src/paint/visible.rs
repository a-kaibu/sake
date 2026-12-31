//! 見える範囲の問い合わせ。

use sake_gdiplus_rules::clip::{Block, bounds_of};
use sake_gdiplus_rules::graphics::{Graphics, Settings};
use sake_gdiplus_rules::status::Status;
use sake_winapi::args::GpGraphics;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::cases::GdiplusCase;
use crate::objects::{answer, held};
use crate::paint::{State, surface_of};

/// 見える範囲 (切り抜きのうち絵の中の描いてよい画素) を含む長方形と、描く先の設定。
fn seen(state: &State<'_>, graphics: u32) -> Result<Result<(Option<Block>, Settings), Status>, Halt> {
    let held_graphics: &Graphics = match held(state.image.graphics, graphics)? {
        Ok(found) => found,
        Err(status) => return Ok(Err(status)),
    };
    let settings = held_graphics.settings();
    Ok(surface_of(state, held_graphics)?.map(|surface| (settings.seen().met(&surface).bounds(), settings)))
}

/// `GdipGetVisibleClipBounds(描く先, 出力先)`。
///
/// # Errors
///
/// 借りられない描く先、回転か傾きのある変換、書けない出力先。
///
/// # 契約
/// - 拒む: 回転か傾きのある変換の下は `UnmeasuredClip`
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は見える範囲を四つの REAL で書いて Ok @test(sake::guests gdipclip::the_default_host_matches_windows) @test(sake_gdiplus_core::paint::tests::a_surface_is_what_the_target_shows)
pub fn get_visible_clip_bounds(mut state: State<'_>, (graphics, out): (GpGraphics, Va)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let (block, settings) = match seen(&state, graphics.0)? {
        Ok(found) => found,
        Err(status) => return Ok(answer(status)),
    };
    if settings.shifted() {
        return Err(Halt::Refused(GdiplusCase::ShiftedPixels.into()));
    }
    let bounds = bounds_of(block, &settings.placing(), settings.page.dots()).ok_or_else(|| Halt::Refused(GdiplusCase::UnmeasuredClip.into()))?;
    state.image.guest.write(out, bounds.map(|value| value.bits().to_le_bytes()).as_flattened())?;
    Ok(answer(Status::Ok))
}

/// `GdipIsVisibleClipEmpty(描く先, 出力先)`。
///
/// # Errors
///
/// 借りられない描く先、書けない出力先。
///
/// # 契約
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は見える範囲が空なら 1、他は 0 を書いて Ok @test(sake::guests gdipclip::the_default_host_matches_windows) @test(sake_gdiplus_core::paint::tests::a_surface_is_what_the_target_shows)
pub fn is_visible_clip_empty(mut state: State<'_>, (graphics, out): (GpGraphics, Va)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let empty = match seen(&state, graphics.0)? {
        Ok((block, _)) => u32::from(block.is_none()),
        Err(status) => return Ok(answer(status)),
    };
    state.image.guest.write(out, &empty.to_le_bytes())?;
    Ok(answer(Status::Ok))
}
