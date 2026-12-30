//! 面の色のキーと色表: 色のキー、色表を面に付けること、色表の色。

use super::screen::{present, repaint};
use super::surface::pixels_of;
use sake_ddraw_core::palette;
use sake::win::args::{ComObject, DataLength, Flags, Index};
use super::api::*;
use super::refs::{drop_ref, retain, surface_version};
use sake_ddraw_core::creation::DDSCAPS2_MIPMAPSUBLEVEL;
use super::faces::SurfaceVersion;
use super::desc::{ColorKey, Layout};
use super::{Entries, Palette};
use sake::end::End;
use sake::win::kernel32::vm::ended;
use sake_ddraw_core::palette::calls::{entry_range, key_flags};
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::guest::Va;
use sake::win::{Reply, state};

const DDERR_NOTONMIPMAPSUBLEVEL: u32 = 0x8876_025b;

/// # 契約
/// - 拒む: 面でない、主面、読めないキーなら `End`。IDirectDrawSurface7 のミップマップの下の段は DDERR_NOTONMIPMAPSUBLEVEL @test(sake::guests ddparts::the_default_host_matches_windows)。
///   次に [`key_flags`] の誤りと、DDCKEY_COLORSPACE の低い値と高い値の違うキーは DDERR_NOCOLORKEYHW
/// - 後: 面の転送元の色のキーを、渡された低い値のままにして DD_OK。NULL ならキーを外す @test(sake::guests ddflags::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — キーを読むために借りる。面は変えない
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn set_color_key(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, key): (ComObject, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::SetColorKey";
    let current = surface(ctx.dll(), API, this.0)?;
    pixels_of(current, API)?;
    if current.caps.caps2 & DDSCAPS2_MIPMAPSUBLEVEL != 0 && surface_version(ctx.dll(), API, this.0)? == SurfaceVersion::Seventh {
        return Ok(Reply::Return(DDERR_NOTONMIPMAPSUBLEVEL));
    }
    // 実機: NULL はキーを外して DD_OK (ddraw.golden の keynone)。
    if let Some(error) = key_flags(flags.0) {
        return Ok(Reply::Return(error));
    }
    if key.get() == 0 {
        surface_mut(ctx.dll_mut(), API, this.0)?.key = None;
        return Ok(Reply::Return(DD_OK));
    }
    let ColorKey { low, high } = ColorKey::read(&read_in(ctx, API, key.get(), ColorKey::LEN)?).ok_or(state("構造体の長さ"))?;
    // 実機: DDCKEY_COLORSPACE の無いキーは high を見ない (ddflags.golden の setkey.range、d3d7ckey.golden の keyrange・keylow)。
    // 範囲のキーは、転送が範囲を扱えないので拒む。
    if flags.0 & DDCKEY_COLORSPACE != 0 && low != high {
        return Ok(Reply::Return(DDERR_NOCOLORKEYHW));
    }
    surface_mut(ctx.dll_mut(), API, this.0)?.key = Some(low);
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でないか、色表でないハンドルなら `End`。8 ビットの面と 256 色の色表の組でなければ DDERR_INVALIDPIXELFORMAT、
///   色表の無い面から外せば DDERR_NOPALETTEATTACHED、IDirectDrawSurface7 のミップマップの下の段は DDERR_NOTONMIPMAPSUBLEVEL @test(sake::guests ddmips::the_default_host_matches_windows)
/// - 後: 色表の参照を一つ増やして面に付け (NULL なら外し)、前の色表の参照を一つ減らし、一意さの数を一つ増やして DD_OK @test(sake::guests ddunique::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で面が無いと分かる (内部の不変条件の違反)
/// - 順序: 参照を増やしてから面に付け、前の色表を手放す
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn set_palette(ctx: &mut Ctx<'_, '_, Ddraw>, (this, palette): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::SetPalette";
    let current = surface(ctx.dll(), API, this.0)?;
    // 実機: IDirectDrawSurface7 だけが、ミップマップの下の段の色表を断る (ddmips.golden)。
    if current.caps.caps2 & DDSCAPS2_MIPMAPSUBLEVEL != 0 && surface_version(ctx.dll(), API, this.0)? == SurfaceVersion::Seventh {
        return Ok(Reply::Return(DDERR_NOTONMIPMAPSUBLEVEL));
    }
    let (format, previous) = (current.format(), current.palette);
    let attached = if palette.0 == 0 {
        if previous.is_none() {
            return Ok(Reply::Return(DDERR_NOPALETTEATTACHED));
        }
        None
    } else {
        if !Palette::fits(palette_mut(ctx.dll_mut(), API, palette.0)?.caps, format) {
            return Ok(Reply::Return(DDERR_INVALIDPIXELFORMAT));
        }
        retain(ctx, API, palette.0)?;
        Some(palette.0)
    };
    let current = surface_mut(ctx.dll_mut(), API, this.0)?;
    current.palette = attached;
    current.rewritten();
    if let Some(previous) = previous {
        drop_ref(ctx, previous)?;
    }
    present(ctx, this.0)?;
    Ok(Reply::Return(DD_OK))
}

/// 範囲の PALETTEENTRY (DDPCAPS_8BITENTRIES なら項目ごとの 1 バイト) のうち [`palette::writes`] の項目を入力の値にして DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn set_entries(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, start, count, entries): (ComObject, Flags, Index, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawPalette::SetEntries";
    let Some(range) = entry_range(&mut ctx.dll_mut().table, (this, flags, start, count)).map_err(|halt| ended(API, halt))? else { return Ok(Reply::Return(DDERR_INVALIDPARAMS)) };
    let held = palette_mut(ctx.dll_mut(), API, this.0)?;
    let made = palette::Made { caps: held.caps, colors: palette::colors(held.caps), indexed: matches!(held.entries, Entries::Indices(_)) };
    let length = palette::table_bytes(made, count.0).ok_or(state("色表の長さ"))?;
    let bytes = read_in(ctx, API, entries.get(), length)?;
    let Palette { owner: _, caps, entries } = palette_mut(ctx.dll_mut(), API, this.0)?;
    match entries {
        Entries::Colors(table) => {
            let slots = table.get_mut(range).ok_or(state("色表の範囲"))?;
            for ((slot, color), index) in slots.iter_mut().zip(bytes.as_chunks::<4>().0).zip(start.0..) {
                if palette::writes(*caps, palette::Entry(index)) {
                    *slot = *color;
                }
            }
        }
        Entries::Indices(table) => table.get_mut(range).ok_or(state("色表の範囲"))?.copy_from_slice(&bytes),
    }
    repaint(ctx, this.0)?;
    Ok(Reply::Return(DD_OK))
}
