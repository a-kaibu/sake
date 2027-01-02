//! IDirectDrawSurface::SetPalette と IDirectDrawPalette::SetEntries: 色表を替えて、主面を見せ直す。

#[cfg(test)]
mod tests;

use sake_num::host_len;
use sake_winapi::args::{ComObject, DataLength, Flags, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::calls::entry_range;
use super::{Entry, Made, colors, table_bytes, writes};
use crate::borrow::Surfaces;
use crate::codes::{DD_OK, DDERR_INVALIDPARAMS, DDERR_INVALIDPIXELFORMAT, DDERR_NOPALETTEATTACHED, DDERR_NOTONMIPMAPSUBLEVEL};
use crate::creation::{DDSCAPS_PRIMARYSURFACE, DDSCAPS2_MIPMAPSUBLEVEL};
use crate::device7::broken;
use crate::effects::{Effect, Effected, Effecting, freeing, Effects};
use crate::faces::SurfaceVersion;
use crate::objects::Kind;
use crate::planes::{Entries, Palette};

/// 面に色表を付ける (NULL なら外す)。
///
/// # 契約
/// - 拒む: 面でないか、色表でないハンドルなら扱わない使い方。8 ビットの面と 256 色の色表の組でなければ DDERR_INVALIDPIXELFORMAT、色表の無い面から外せば DDERR_NOPALETTEATTACHED、IDirectDrawSurface7 のミップマップの下の段は DDERR_NOTONMIPMAPSUBLEVEL @test(sake::guests ddmips::the_default_host_matches_windows)
/// - 後: 色表の参照を一つ増やして面に付け、前の色表の参照を一つ減らし、一意さの数を一つ増やして DD_OK @test(sake::guests ddunique::the_default_host_matches_windows)
/// - 順序: 参照を増やしてから面に付け、前の色表を手放す
pub struct SetPalette;

impl Effecting for SetPalette {
    type Args = (ComObject, ComObject);

    fn run(state: Surfaces<'_>, (this, palette): Self::Args, effects: &mut Effects) -> Result<u32, Halt> {
        let current = state.table.surface(this.0)?;
        // 実機: IDirectDrawSurface7 だけが、ミップマップの下の段の色表を断る (ddmips.golden)。
        if current.caps.caps2 & DDSCAPS2_MIPMAPSUBLEVEL != 0 && state.table.surface_version(this.0)? == SurfaceVersion::Seventh {
            return Ok(DDERR_NOTONMIPMAPSUBLEVEL);
        }
        let (format, previous) = (current.format(), current.palette);
        let attached = if palette.0 == 0 {
            if previous.is_none() {
                return Ok(DDERR_NOPALETTEATTACHED);
            }
            None
        } else {
            if !Palette::fits(state.table.palette_mut(palette.0)?.caps, format) {
                return Ok(DDERR_INVALIDPIXELFORMAT);
            }
            state.table.retain(palette, 1)?;
            Some(palette.0)
        };
        let current = state.table.surface_mut(this.0)?;
        current.palette = attached;
        current.rewritten();
        if let Some(previous) = previous {
            let mut freed = Vec::new();
            state.table.release(ComObject(previous), 1, &mut freed)?;
            freeing(freed, effects);
        }
        effects.push(Effect::Present(this.0));
        Ok(DD_OK)
    }
}

/// 範囲の PALETTEENTRY (DDPCAPS_8BITENTRIES なら項目ごとの 1 バイト) のうち、書ける項目を入力の値にして、色表を付けた主面を見せ直す。
pub struct SetEntries;

impl Effecting for SetEntries {
    type Args = (ComObject, Flags, Index, DataLength, Va);

    fn run(mut state: Surfaces<'_>, (this, flags, start, count, entries): Self::Args, effects: &mut Effects) -> Result<u32, Halt> {
        let Some(range) = entry_range(state.table, (this, flags, start, count))? else { return Ok(DDERR_INVALIDPARAMS) };
        let held = state.table.palette_mut(this.0)?;
        let made = Made { caps: held.caps, colors: colors(held.caps), indexed: matches!(held.entries, Entries::Indices(_)) };
        let length = table_bytes(made, count.0).ok_or(broken("色表の長さ"))?;
        let bytes = state.read(entries, host_len(length))?;
        let Palette { owner: _, caps, entries } = state.table.palette_mut(this.0)?;
        match entries {
            Entries::Colors(table) => {
                let slots = table.get_mut(range).ok_or(broken("色表の範囲"))?;
                for ((slot, color), index) in slots.iter_mut().zip(bytes.as_chunks::<4>().0).zip(start.0..) {
                    if writes(*caps, Entry(index)) {
                        *slot = *color;
                    }
                }
            }
            Entries::Indices(table) => table.get_mut(range).ok_or(broken("色表の範囲"))?.copy_from_slice(&bytes),
        }
        for (at, object) in &state.table.objects {
            if matches!(&object.kind, Kind::Surface(surface) if surface.palette == Some(this.0) && surface.is(DDSCAPS_PRIMARYSURFACE)) {
                effects.push(Effect::Present(*at));
            }
        }
        Ok(DD_OK)
    }
}

/// SetPalette の行。
pub type SetSurfacePalette = Effected<SetPalette>;
/// SetEntries の行。
pub type SetPaletteEntries = Effected<SetEntries>;
