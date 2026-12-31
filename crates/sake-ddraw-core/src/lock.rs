//! 面の Lock と Unlock、GetDC と ReleaseDC。

pub mod dc;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_raster::geom::Point;
use sake_raster::surface::plane::{Plane, Rect};
use sake_winapi::args::{ComObject, Flags, Handle};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{DD_OK, DDERR_INVALIDPARAMS, DDERR_INVALIDRECT, DDERR_NOTLOCKED, DDERR_SURFACEBUSY};
use crate::device7::broken;
use crate::effects::{Effect, Effecting};
use crate::faces::form_of;
use crate::planes::Held;
use crate::surface::{Surface, describe};

/// DDLOCK_WAIT。
pub const DDLOCK_WAIT: u32 = 0x1;
/// DDLOCK_READONLY。
pub const DDLOCK_READONLY: u32 = 0x10;
/// DDLOCK_WRITEONLY。
pub const DDLOCK_WRITEONLY: u32 = 0x20;
/// DDLOCK_NOSYSLOCK。
pub const DDLOCK_NOSYSLOCK: u32 = 0x800;
/// DDLOCK_DONOTWAIT。
pub const DDLOCK_DONOTWAIT: u32 = 0x4000;

/// 矩形が重なるか (左上を含み右下を含まない)。
const fn overlaps(a: Rect, b: Rect) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

/// 面いっぱいの矩形。
fn full_rect(plane: &Plane) -> Result<Rect, Halt> {
    Ok(Rect { left: 0, top: 0, right: i32::try_from(plane.width()).map_err(|_| broken("面の幅"))?, bottom: i32::try_from(plane.height()).map_err(|_| broken("面の高さ"))? })
}

/// Lock できる矩形か。`full` は面いっぱいの矩形。
///
/// # 契約
/// - 後: 四辺が `full` の中にあり、裏返しでなければ真 (空は通る) @kani(ddraw_lock_rectangles)
#[must_use]
pub const fn lockable(area: Rect, full: Rect) -> bool {
    full.left <= area.left && area.left <= area.right && area.right <= full.right && full.top <= area.top && area.top <= area.bottom && area.bottom <= full.bottom
}

/// Lock の旗を受けるか。
///
/// # 契約
/// - 後: DDLOCK_WAIT・READONLY・WRITEONLY・NOSYSLOCK・NOOVERWRITE・DISCARDCONTENTS・DONOTWAIT・HASVOLUMETEXTUREBOXRECT の組なら真 @kani(ddraw_lock_flags) @test(sake::guests ddflags::the_default_host_matches_windows)
#[must_use]
pub const fn lock_flags(flags: u32) -> bool {
    const NOOVERWRITE: u32 = 0x1000;
    const DISCARDCONTENTS: u32 = 0x2000;
    const HASVOLUMETEXTUREBOXRECT: u32 = 0x1_0000;
    flags & !(DDLOCK_WAIT | DDLOCK_READONLY | DDLOCK_WRITEONLY | DDLOCK_NOSYSLOCK | NOOVERWRITE | DISCARDCONTENTS | DDLOCK_DONOTWAIT | HASVOLUMETEXTUREBOXRECT) == 0
}

/// 面の画素の番地。主面は画素を持たない。
fn pixels_of(surface: &Surface) -> Result<u32, Halt> {
    surface.backing.map(|backing| backing.pixels).ok_or(Halt::Refused(DdrawCase::PrimaryDirectAccess.into()))
}

/// RECT を読む (NULL なら `None`)。
fn rect_at(state: &mut Surfaces<'_>, at: Va) -> Result<Option<Rect>, Halt> {
    if at.get() == 0 {
        return Ok(None);
    }
    let bytes = state.read(at, 16)?.try_into().map_err(|_| broken("RECT の長さ"))?;
    Ok(Some(Rect::from_bytes(bytes)))
}

/// 面の矩形を Lock する。
///
/// # 契約
/// - 後: 面の外の矩形は DDERR_INVALIDPARAMS、開いている DC か重なる Lock があれば DDERR_SURFACEBUSY。ほかは面の Lock に矩形を足し、矩形の左上の画素の番地。重ならない矩形は同時に Lock できる @test(sake::guests ddlock::the_default_host_matches_windows)
fn hold(state: &mut Surfaces<'_>, (this, rect): (u32, Va), readonly: bool) -> Result<Result<u32, u32>, Halt> {
    let current = state.table.surface(this)?;
    pixels_of(current)?;
    // 実機: GetDC が開いている面の Lock は DDERR_SURFACEBUSY (dddc.golden の dc-lock)。
    if current.dc.is_some() {
        return Ok(Err(DDERR_SURFACEBUSY));
    }
    let area = rect_at(state, rect)?;
    let current = state.table.surface_mut(this)?;
    let pixels = pixels_of(current)?;
    let full = full_rect(&current.plane)?;
    // 実機: 空 (左と右が同じ) は通るが、裏返し・負・面の外は DDERR_INVALIDPARAMS (ddlock.golden の rects-8)。
    let held = match area {
        None => full,
        Some(area) if lockable(area, full) => area,
        Some(_) => return Ok(Err(DDERR_INVALIDPARAMS)),
    };
    // 実機: 重なる Lock があれば DDERR_SURFACEBUSY、重ならなければ同時に Lock できる (tworects)。
    if current.locks.iter().any(|lock| overlaps(lock.area, held)) {
        return Ok(Err(DDERR_SURFACEBUSY));
    }
    let x = u32::try_from(held.left).map_err(|_| broken("矩形の左"))?;
    let y = u32::try_from(held.top).map_err(|_| broken("矩形の上"))?;
    let pointer = current.plane.corner_from(pixels, Point { x, y }).ok_or(broken("矩形の番地"))?;
    current.locks.push(Held { area: held, readonly });
    Ok(Ok(pointer))
}

/// IDirectDrawSurface::Lock。
///
/// # Errors
///
/// 面でない、主面、読み書きできない引数なら扱わない使い方。
///
/// # 契約
/// - 後: NULL かどちらの記述でもない大きさ、[`lock_flags`] の受けない旗と、空か面の外へ出る矩形は DDERR_INVALIDPARAMS。矩形 (無ければ全体) の左上の画素の番地を持つ、渡された大きさの記述を書き、面の Lock に矩形を足して DD_OK。どの版の面もどちらの大きさの記述も受ける @test(sake::guests ddlock::the_default_host_matches_windows) @test(sake::guests ddver::the_default_host_matches_windows)
/// - 順序: Lock を足してから記述を書く
pub fn lock(mut state: Surfaces<'_>, (this, rect, desc, flags, _event): (ComObject, Va, Va, Flags, Handle)) -> Result<Answer, Halt> {
    state.table.surface(this.0)?;
    let form = if desc.get() == 0 { None } else { form_of(state.word(desc)?) };
    let Some(form) = form else { return Ok(Answer::new(DDERR_INVALIDPARAMS)) };
    if !lock_flags(flags.0) {
        return Ok(Answer::new(DDERR_INVALIDPARAMS));
    }
    let pointer = match hold(&mut state, (this.0, rect), flags.0 & DDLOCK_READONLY != 0)? {
        Ok(pointer) => pointer,
        Err(error) => return Ok(Answer::new(error)),
    };
    let bytes = describe(state.table.surface(this.0)?, pointer, form).bytes_of(form);
    state.put(desc, &bytes)?;
    Ok(Answer::new(DD_OK))
}

/// IDirectDrawSurface::Unlock。
///
/// # 契約
/// - 後: Lock していなければ DDERR_NOTLOCKED。Lock の後で開いた DC が残れば DDERR_INVALIDRECT。NULL なら最初の Lock、矩形ならその矩形の Lock を一つ外して DD_OK (合わなければ DDERR_NOTLOCKED)。読むだけの Lock でなければ一意さの数を一つ増やす @test(sake::guests ddunique::the_default_host_matches_windows)
pub struct Unlock;

impl Effecting for Unlock {
    type Args = (ComObject, Va);

    fn run(mut state: Surfaces<'_>, (this, rect): Self::Args, effects: &mut Vec<Effect>) -> Result<u32, Halt> {
        let current = state.table.surface(this.0)?;
        if current.locks.is_empty() {
            return Ok(DDERR_NOTLOCKED);
        }
        // 実機: Lock したまま開いた DC が残る面の Unlock は DDERR_INVALIDRECT で、Lock は残る (kikizake dddc の dc-locked)。
        if current.dc.is_some() {
            return Ok(DDERR_INVALIDRECT);
        }
        let area = rect_at(&mut state, rect)?;
        let current = state.table.surface_mut(this.0)?;
        // 実機: NULL は最初の Lock を外す (kikizake ddlock)。面いっぱいの矩形は NULL で Lock した全体にも合う (Lock が全体の矩形で覚える)。
        let held = match area {
            None => Some(0),
            Some(area) => current.locks.iter().position(|lock| lock.area == area),
        };
        let Some(at) = held else { return Ok(DDERR_NOTLOCKED) };
        // 実機: 読むだけの Lock は、面の中身を変えない (guest/ddunique.golden の lock read)。
        if !current.locks.remove(at).readonly {
            current.rewritten();
        }
        effects.push(Effect::Present(this.0));
        Ok(DD_OK)
    }
}
