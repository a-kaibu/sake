//! 面の色のキーと色表: 色のキー、色表を面に付けること、色表の色。

use super::screen::{present, repaint};
use super::surface::{E_FAIL, pixels_of};
use sake_ddraw_core::palette;
use sake::win::args::{ComObject, DataLength, Flags, Index};
use super::api::*;
use super::refs::{drop_ref, lend, retain, surface_version};
use sake_ddraw_core::creation::DDSCAPS2_MIPMAPSUBLEVEL;
use super::faces::SurfaceVersion;
use super::desc::{ColorKey, Layout};
use super::{Entries, Palette};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::guest::{Va, host_len};
use sake::win::ole32::com::{IID_IUNKNOWN, guid};
use sake::win::{Reply, state};


/// IDirectDrawPalette の IID。
const IID_PALETTE: [u8; 16] = guid(0x6C14DB84_A733_11CE_A521_0020AF0BE560);

const DDERR_NOTONMIPMAPSUBLEVEL: u32 = 0x8876_025b;

/// SetColorKey の旗 `flags` を拒むエラー。
///
/// # 契約
/// - 後: 知らない旗があるか、転送と重ね合わせのどのキーも指さなければ DDERR_INVALIDPARAMS、転送元のキーのほかを指せば DDERR_NOCOLORKEYHW。
///   DDCKEY_SRCBLT と DDCKEY_COLORSPACE だけなら `None` @kani(ddraw_color_key_flags) @test(sake::guests ddflags::the_default_host_matches_windows)
pub(super) const fn key_flags(flags: u32) -> Option<u32> {
    let others = DDCKEY_DESTBLT | DDCKEY_DESTOVERLAY | DDCKEY_SRCOVERLAY;
    if flags & !(DDCKEY_COLORSPACE | DDCKEY_SRCBLT | others) != 0 || flags & !DDCKEY_COLORSPACE == 0 {
        Some(DDERR_INVALIDPARAMS)
    } else if flags & others != 0 {
        Some(DDERR_NOCOLORKEYHW)
    } else {
        None
    }
}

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
/// - 拒む: 面でないか、書けない出力先なら `End`。宛先のキーと、決めていない転送元のキーは DDERR_NOCOLORKEY、ほかの旗は DDERR_INVALIDPARAMS @test(sake::guests ddflags::the_default_host_matches_windows)
/// - 後: 低い値と高い値を共にキーにした DDCOLORKEY を書いて DD_OK
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn get_color_key(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, key): (ComObject, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetColorKey";
    // 実機: 0 のフラグは DDERR_INVALIDPARAMS、キーを決めていなければ DDERR_NOCOLORKEY を返す (ddkey.golden)。
    let value = match flags.0 {
        DDCKEY_SRCBLT => surface(ctx.dll(), API, this.0)?.key,
        DDCKEY_DESTOVERLAY | DDCKEY_DESTBLT => None,
        _ => return Ok(Reply::Return(DDERR_INVALIDPARAMS)),
    };
    let Some(value) = value else {
        return Ok(Reply::Return(DDERR_NOCOLORKEY));
    };
    write_out(ctx, API, key.get(), &ColorKey { low: value, high: value }.bytes())?;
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

/// 色表の参照を一つ増やしてそのハンドルを書き、DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_palette(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetPalette";
    let Some(palette) = surface(ctx.dll(), API, this.0)?.palette else { return Ok(Reply::Return(DDERR_NOPALETTEATTACHED)) };
    // 渡す色表は参照を一つ増やす (実機: 受け取った色表の Release が 2 を返す)。
    lend(ctx, API, out.get(), palette)?;
    Ok(Reply::Return(DD_OK))
}

/// 色表 `this` の範囲 `first..first+count` の、PALETTEENTRY の位置。色数を超えるなら DDERR_INVALIDPARAMS を返す側に回す (実機の応答)。
///
/// # 契約
/// - 拒む: 色表でなければ `End`
/// - 後: 色数に収まる空でない範囲ならその範囲の位置、0 以外の旗か、空か超えるなら DDERR_INVALIDPARAMS @test(sake::guests ddflags::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, (ComObject, Flags, Index, DataLength)) -> Result<Result<core::ops::Range<usize>, Reply>, End>)]
fn entry_range(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, (this, flags, first, count): (ComObject, Flags, Index, DataLength)) -> Result<Result<core::ops::Range<usize>, Reply>, End> {
    let colors = palette::colors(palette_mut(ctx.dll_mut(), api, this.0)?.caps);
    if flags.0 != 0 {
        return Ok(Err(Reply::Return(DDERR_INVALIDPARAMS)));
    }
    Ok(palette::span(colors, palette::Run { first: first.0, count: count.0 }).map(|span| host_len(span.start)..host_len(span.end)).ok_or(Reply::Return(DDERR_INVALIDPARAMS)))
}

/// 作ったときの DDPCAPS_* を書いて DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_caps(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawPalette::GetCaps";
    let caps = palette_mut(ctx.dll_mut(), API, this.0)?.caps;
    write_out(ctx, API, out.get(), &caps.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// 範囲の PALETTEENTRY (DDPCAPS_8BITENTRIES なら項目ごとの 1 バイト) を書いて DD_OK。色数を超える範囲なら DDERR_INVALIDPARAMS。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn get_entries(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, base, count, entries): (ComObject, Flags, Index, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawPalette::GetEntries";
    let range = match entry_range(ctx, API, (this, flags, base, count))? {
        Ok(range) => range,
        Err(reply) => return Ok(reply),
    };
    let bytes = match &palette_mut(ctx.dll_mut(), API, this.0)?.entries {
        Entries::Colors(table) => table.get(range).ok_or(state("色表の範囲"))?.concat(),
        Entries::Indices(table) => table.get(range).ok_or(state("色表の範囲"))?.to_vec(),
    };
    write_out(ctx, API, entries.get(), &bytes)?;
    Ok(Reply::Return(DD_OK))
}

/// 範囲の PALETTEENTRY (DDPCAPS_8BITENTRIES なら項目ごとの 1 バイト) のうち [`palette::writes`] の項目を入力の値にして DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn set_entries(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, start, count, entries): (ComObject, Flags, Index, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawPalette::SetEntries";
    let range = match entry_range(ctx, API, (this, flags, start, count))? {
        Ok(range) => range,
        Err(reply) => return Ok(reply),
    };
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

/// # 契約
/// - 拒む: パレットでない、読めない IID か書けない出力先なら `End`
/// - 後: IDirectDrawPalette か IUnknown なら参照を増やして自らを返し DD_OK、他は E_FAIL
///   (実機の癖 — E_NOINTERFACE でない。正しい IID に NULL の出力先は実機でクラッシュするので測っていない) @test(sake::guests ddobj::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn query_interface_palette(ctx: &mut Ctx<'_, '_, Ddraw>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawPalette::QueryInterface";
    palette_mut(ctx.dll_mut(), API, this.0)?;
    let wanted = read_in(ctx, API, iid.get(), 16)?;
    // 実機: 知らない IID は E_NOINTERFACE でなく E_FAIL (ddobj.golden の pal-qi-bogus)。
    if wanted != IID_PALETTE && wanted != IID_IUNKNOWN {
        return Ok(Reply::Return(E_FAIL));
    }
    lend(ctx, API, out.get(), this.0)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: パレットでなければ `End`
/// - 後: 作ってあるパレットなので DDERR_ALREADYINITIALIZED (0x88760005) @test(sake::guests ddobj::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn initialize_palette(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _dd, _flags, _entries): (ComObject, ComObject, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawPalette::Initialize";
    palette_mut(ctx.dll_mut(), API, this.0)?;
    // 実機: 引数に関わらず 0x88760005 (ddobj.golden の pal-init-null)。
    Ok(Reply::Return(0x8876_0005))
}
