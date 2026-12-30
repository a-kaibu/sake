//! 面の Lock と Unlock、GetDC と ReleaseDC。

use super::screen::present;
use super::surface::{describe, pixels_of};
use sake_ddraw_core::faces::form_of;
use sake_raster::geom::{Point, Size};
use sake::win::args::{ComObject, Flags, Hdc};
use sake::win::handles::Handle as KernelHandle;
use super::api::*;
use sake_raster::surface::plane::{Format, Plane, Rect};
use super::{Entries, Held};
use sake_gdi32::surface::{Depth, Layout as GdiLayout, Quad};
use sake_gdi32::{Dib, Lent};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::guest::Va;
use sake::win::{Reply, state};

const DDERR_CANTCREATEDC: u32 = 0x8876_0249;

/// 矩形が重なるか (左上を含み右下を含まない)。
const fn overlaps(a: Rect, b: Rect) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

/// 面いっぱいの矩形。
fn full_rect(plane: &Plane) -> Result<Rect, End> {
    Ok(Rect { left: 0, top: 0, right: i32::try_from(plane.width()).map_err(|_| state("面の幅"))?, bottom: i32::try_from(plane.height()).map_err(|_| state("面の高さ"))? })
}

/// Lock できる矩形か。`full` は面いっぱいの矩形。
///
/// # 契約
/// - 後: 四辺が `full` の中にあり、裏返しでなければ真 (空は通る) @kani(ddraw_lock_rectangles)
pub(super) const fn lockable(area: Rect, full: Rect) -> bool {
    full.left <= area.left && area.left <= area.right && area.right <= full.right && full.top <= area.top && area.top <= area.bottom && area.bottom <= full.bottom
}

/// 面の矩形を Lock する。
///
/// # 契約
/// - 拒む: 面でない、主面、読めない矩形なら `End`
/// - 後: 面の外の矩形は DDERR_INVALIDPARAMS、開いている DC か重なる Lock があれば DDERR_SURFACEBUSY。ほかは面の Lock に矩形を足し、矩形の左上の画素の番地。重ならない矩形は同時に Lock できる @test(sake::guests ddlock::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 矩形を読むために借りる。Lock は足さない
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, (u32, u32), bool) -> Result<Result<u32, u32>, End>)]
fn hold(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, (this, rect): (u32, u32), readonly: bool) -> Result<Result<u32, u32>, End> {
    let current = surface(ctx.dll(), api, this)?;
    let pixels = pixels_of(current, api)?;
    // 実機: GetDC が開いている面の Lock は DDERR_SURFACEBUSY (dddc.golden の dc-lock)。
    if current.dc.is_some() {
        return Ok(Err(DDERR_SURFACEBUSY));
    }
    let area = read_rect(ctx, api, rect)?;
    let current = surface(ctx.dll(), api, this)?;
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
    let x = u32::try_from(held.left).map_err(|_| state("矩形の左"))?;
    let y = u32::try_from(held.top).map_err(|_| state("矩形の上"))?;
    let pointer = current.plane.corner_from(pixels, Point { x, y }).ok_or(state("矩形の番地"))?;
    surface_mut(ctx.dll_mut(), api, this)?.locks.push(Held { area: held, readonly });
    Ok(Ok(pointer))
}

/// Lock の旗を受けるか。
///
/// # 契約
/// - 後: DDLOCK_WAIT・READONLY・WRITEONLY・NOSYSLOCK・NOOVERWRITE・DISCARDCONTENTS・DONOTWAIT・HASVOLUMETEXTUREBOXRECT の組なら真 @kani(ddraw_lock_flags) @test(sake::guests ddflags::the_default_host_matches_windows)
pub(super) const fn lock_flags(flags: u32) -> bool {
    const NOOVERWRITE: u32 = 0x1000;
    const DISCARDCONTENTS: u32 = 0x2000;
    const HASVOLUMETEXTUREBOXRECT: u32 = 0x1_0000;
    flags & !(DDLOCK_WAIT | DDLOCK_READONLY | DDLOCK_WRITEONLY | DDLOCK_NOSYSLOCK | NOOVERWRITE | DISCARDCONTENTS | DDLOCK_DONOTWAIT | HASVOLUMETEXTUREBOXRECT) == 0
}

/// # 契約
/// - 拒む: 面でない、主面、読み書きできない引数なら `End`。NULL かどちらの記述でもない大きさ、[`lock_flags`] の受けない旗と、空か面の外へ出る矩形は DDERR_INVALIDPARAMS。開いている DC か重なる Lock があれば DDERR_SURFACEBUSY
/// - 後: 矩形 (無ければ全体) の左上の画素の番地を持つ、渡された大きさの記述を書き、面の Lock に矩形を足して DD_OK。どの版の面もどちらの大きさの記述も受ける @test(sake::guests ddlock::the_default_host_matches_windows) @test(sake::guests ddver::the_default_host_matches_windows)
/// - 順序: Lock を足してから記述を書く
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va, Flags, KernelHandle)) -> Result<Reply, End>)]
pub(super) fn lock(ctx: &mut Ctx<'_, '_, Ddraw>, (this, rect, desc, flags, _event): (ComObject, Va, Va, Flags, KernelHandle)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::Lock";
    surface(ctx.dll(), API, this.0)?;
    let form = if desc.get() == 0 { None } else { form_of(read_word(ctx, API, desc.get())?) };
    let Some(form) = form else { return Ok(Reply::Return(DDERR_INVALIDPARAMS)) };
    if !lock_flags(flags.0) {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    let pointer = match hold(ctx, API, (this.0, rect.get()), flags.0 & DDLOCK_READONLY != 0)? {
        Ok(pointer) => pointer,
        Err(error) => return Ok(Reply::Return(error)),
    };
    let bytes = describe(surface(ctx.dll(), API, this.0)?, pointer, form).bytes_of(form);
    write_out(ctx, API, desc.get(), &bytes)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でないか、読めない矩形なら `End`。Lock していなければ DDERR_NOTLOCKED。Lock の後で開いた DC が残れば DDERR_INVALIDRECT。矩形がどの Lock にも合わなければ DDERR_NOTLOCKED
/// - 後: NULL なら最初の Lock、矩形ならその矩形の Lock を一つ外して DD_OK。読むだけの Lock でなければ一意さの数を一つ増やす @test(sake::guests ddunique::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 矩形を読むために借りる。Lock の印は外さない
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn unlock(ctx: &mut Ctx<'_, '_, Ddraw>, (this, rect): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::Unlock";
    if surface(ctx.dll(), API, this.0)?.locks.is_empty() {
        return Ok(Reply::Return(DDERR_NOTLOCKED));
    }
    // 実機: Lock したまま開いた DC が残る面の Unlock は DDERR_INVALIDRECT で、Lock は残る (kikizake dddc の dc-locked)。
    if surface(ctx.dll(), API, this.0)?.dc.is_some() {
        return Ok(Reply::Return(DDERR_INVALIDRECT));
    }
    let area = read_rect(ctx, API, rect.get())?;
    let current = surface_mut(ctx.dll_mut(), API, this.0)?;
    // 実機: NULL は最初の Lock を外す (kikizake ddlock)。面いっぱいの矩形は NULL で Lock した全体にも合う (Lock が全体の矩形で覚える)。
    let held = match area {
        None => Some(0),
        Some(area) => current.locks.iter().position(|lock| lock.area == area),
    };
    let Some(at) = held else { return Ok(Reply::Return(DDERR_NOTLOCKED)) };
    // 実機: 読むだけの Lock は、面の中身を変えない (guest/ddunique.golden の lock read)。
    if !current.locks.remove(at).readonly {
        current.rewritten();
    }
    present(ctx, this.0)?;
    Ok(Reply::Return(DD_OK))
}

/// PALETTEENTRY (赤・緑・青・フラグ) から GDI の Quad (青・緑・赤・予約) へ。
const fn quad_of(entry: u32) -> Quad {
    let [red, green, blue, flags] = entry.to_le_bytes();
    Quad { blue, green, red, reserved: flags }
}

/// 赤・緑・青を上から並べた 24 ビットの色を、DIB の色へ。
///
/// # 契約
/// - 後: 青・緑・赤と 0 の色 @kani(ddraw_standard_colors_keep_their_channels) @test(sake::guests dddc::the_default_host_matches_windows)
pub(super) const fn quad_of_rgb(color: u32) -> Quad {
    let [blue, green, red, _] = color.to_le_bytes();
    Quad { blue, green, red, reserved: 0 }
}

/// # 契約
/// - 拒む: 面でない、主面 (画素を持たない)、書けない出力先なら `End`。オブジェクトが尽きれば `Limit`。
///   DuplicateSurface の写しは DDERR_CANTCREATEDC、もう DC が開いていれば DDERR_DCALREADYCREATED @test(sake::guests ddcopies::the_default_host_matches_windows)
/// - 後: 面の画素のメモリを描く先にするメモリ DC (面の幅・高さ・行の幅・形式、8 ビットなら付けた色表か
///   標準のパレット) を作り、そのハンドルを書いて DD_OK。DC の描画は面のメモリに直に届く
/// - 失敗: 変えうる ctx — DC やビットマップを作った後で書けずに止まる
/// - 順序: DC を作ってから番地を書き、最後に面の印を付ける
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_dc(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetDC";
    let current = surface(ctx.dll(), API, this.0)?;
    let pixels = pixels_of(current, API)?;
    // 実機: DuplicateSurface の写しは DC を開けない。
    if !current.owns_backing {
        return Ok(Reply::Return(DDERR_CANTCREATEDC));
    }
    // 実機: もう DC が開いていれば DDERR_DCALREADYCREATED (dddc.golden の dc-twice)。
    if current.dc.is_some() {
        return Ok(Reply::Return(DDERR_DCALREADYCREATED));
    }
    let plane = current.plane;
    let depth = match plane.format() {
        Format::Rgb32 | Format::Argb32 => Depth::Rgb32,
        Format::Rgb24 => Depth::Rgb24,
        Format::Rgb555 | Format::Argb1555 => Depth::Rgb555,
        Format::Rgb565 => Depth::Rgb565,
        Format::Indexed8 => Depth::Indexed8,
        // 実機: GDI の描かない形式は DC を開けない (guest/ddblocks.golden)。
        Format::Argb4444 | Format::Raw(_) => return Ok(Reply::Return(DDERR_CANTCREATEDC)),
    };
    let layout = GdiLayout::borrowed(Size { width: plane.width(), height: plane.height() }, depth, plane.pitch()).ok_or(state("面の並び"))?;
    // 8 ビット: 付けた色表か、付けていなければ標準の色を写す。
    let colors = match (depth, current.palette) {
        (Depth::Indexed8, Some(palette)) => {
            let Entries::Colors(table) = &palette_mut(ctx.dll_mut(), API, palette)?.entries else { return Err(state("256 色でない色表を付けた面")) };
            table.iter().map(|entry| quad_of(u32::from_le_bytes(*entry))).collect()
        }
        (Depth::Indexed8, None) => super::tables::DC_COLORS.iter().map(|color| quad_of_rgb(*color)).collect(),
        (Depth::Rgb32 | Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Indexed1 | Depth::Indexed4, _) => Vec::new(),
    };
    let dib = Dib { bits: Va::new(pixels), mapped: plane.bytes(), layout, palette: colors };
    let dc = super::needs::surface_dc(ctx, dib)?;
    write_out(ctx, API, out.get(), &dc.handle().to_le_bytes())?;
    surface_mut(ctx.dll_mut(), API, this.0)?.dc = Some(dc);
    Ok(Reply::Return(DD_OK))
}

/// 面の貸した DC `lent` を、ハンドル `hdc` で返せるか (実機: dddc.golden)。
///
/// # 契約
/// - 拒む: DC を貸していなければ DDERR_NODC、貸していて違うハンドルなら DDERR_INVALIDPARAMS
/// - 後: `Ok` なら `hdc` は貸した DC @kani(ddraw_returnable_dc) @test(sake::guests dddc::the_default_host_matches_windows)
pub(super) const fn returnable(lent: Option<u32>, hdc: u32) -> Result<(), u32> {
    match lent {
        None => Err(DDERR_NODC),
        Some(dc) if dc != hdc => Err(DDERR_INVALIDPARAMS),
        Some(_) => Ok(()),
    }
}

/// # 契約
/// - 拒む: 面でなければ `End`。DC を開いていなければ DDERR_NODC、開いていて違うハンドルなら DDERR_INVALIDPARAMS
/// - 後: DC を消し (画素のメモリは面のものなので解放しない)、一意さの数を一つ増やして DD_OK @test(sake::guests ddunique::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — DC を消した後で止まる
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Hdc)) -> Result<Reply, End>)]
pub(super) fn release_dc(ctx: &mut Ctx<'_, '_, Ddraw>, (this, hdc): (ComObject, Hdc)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::ReleaseDC";
    let lent = surface(ctx.dll(), API, this.0)?.dc.as_ref().map(Lent::handle);
    if let Err(error) = returnable(lent, hdc.0) {
        return Ok(Reply::Return(error));
    }
    let current = surface_mut(ctx.dll_mut(), API, this.0)?;
    if let Some(lent) = current.dc.take() {
        current.rewritten();
        super::needs::drop_surface_dc(ctx, &lent);
    }
    present(ctx, this.0)?;
    Ok(Reply::Return(DD_OK))
}
