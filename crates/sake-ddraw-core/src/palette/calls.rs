//! 色のキーと色表の問い合わせ。

use core::ops::Range;

use sake_num::{guid, host_len};
use sake_winapi::args::{ComObject, DataLength, Flags, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{DD_OK, DDCKEY_COLORSPACE, DDCKEY_DESTBLT, DDCKEY_DESTOVERLAY, DDCKEY_SRCBLT, DDCKEY_SRCOVERLAY, DDERR_ALREADYINITIALIZED, DDERR_INVALIDPARAMS, DDERR_NOCOLORKEY, DDERR_NOCOLORKEYHW, DDERR_NOPALETTEATTACHED, DDERR_NOTONMIPMAPSUBLEVEL, E_FAIL};
use crate::creation::DDSCAPS2_MIPMAPSUBLEVEL;
use crate::device7::broken;
use crate::faces::SurfaceVersion;
use crate::objects::Table;
use crate::palette::{Run, colors, span};
use crate::planes::Entries;
use crate::wire::{ColorKey, Layout};

/// IDirectDrawPalette の IID。
const IID_PALETTE: [u8; 16] = guid(0x6C14DB84_A733_11CE_A521_0020AF0BE560);
/// IUnknown の IID。
const IID_IUNKNOWN: [u8; 16] = guid(0x00000000_0000_0000_C000_000000000046);

/// SetColorKey の旗 `flags` を拒むエラー。
///
/// # 契約
/// - 後: 知らない旗があるか、転送と重ね合わせのどのキーも指さなければ DDERR_INVALIDPARAMS、転送元のキーのほかを指せば DDERR_NOCOLORKEYHW。
///   DDCKEY_SRCBLT と DDCKEY_COLORSPACE だけなら `None` @kani(ddraw_color_key_flags) @test(sake::guests ddflags::the_default_host_matches_windows)
#[must_use]
pub const fn key_flags(flags: u32) -> Option<u32> {
    let others = DDCKEY_DESTBLT | DDCKEY_DESTOVERLAY | DDCKEY_SRCOVERLAY;
    if flags & !(DDCKEY_COLORSPACE | DDCKEY_SRCBLT | others) != 0 || flags & !DDCKEY_COLORSPACE == 0 {
        Some(DDERR_INVALIDPARAMS)
    } else if flags & others != 0 {
        Some(DDERR_NOCOLORKEYHW)
    } else {
        None
    }
}

/// 面の転送元の色のキーを、渡された低い値のままにして DD_OK。NULL ならキーを外す。
///
/// # Errors
///
/// 面でない、主面、読めないキーなら扱わない使い方。
///
/// # 契約
/// - 後: IDirectDrawSurface7 のミップマップの下の段は DDERR_NOTONMIPMAPSUBLEVEL、次に [`key_flags`] の誤り。DDCKEY_COLORSPACE の低い値と高い値の違うキーは、転送が範囲を扱えないので DDERR_NOCOLORKEYHW @test(sake::guests ddflags::the_default_host_matches_windows) @test(sake::guests ddparts::the_default_host_matches_windows)
pub fn set_color_key(mut state: Surfaces<'_>, (this, flags, key): (ComObject, Flags, Va)) -> Result<Answer, Halt> {
    let current = state.table.surface(this.0)?;
    if current.backing.is_none() {
        return Err(Halt::Refused(DdrawCase::PrimaryDirectAccess.into()));
    }
    let sublevel = current.caps.caps2 & DDSCAPS2_MIPMAPSUBLEVEL != 0;
    if sublevel && state.table.surface_version(this.0)? == SurfaceVersion::Seventh {
        return Ok(Answer::new(DDERR_NOTONMIPMAPSUBLEVEL));
    }
    // 実機: NULL はキーを外して DD_OK (ddraw.golden の keynone)。
    if let Some(error) = key_flags(flags.0) {
        return Ok(Answer::new(error));
    }
    if key.get() == 0 {
        state.table.surface_mut(this.0)?.key = None;
        return Ok(Answer::new(DD_OK));
    }
    let bytes = state.read(key, host_len(ColorKey::LEN))?;
    let ColorKey { low, high } = ColorKey::read(&bytes).ok_or(broken("構造体の長さ"))?;
    // 実機: DDCKEY_COLORSPACE の無いキーは high を見ない (ddflags.golden の setkey.range、d3d7ckey.golden の keyrange・keylow)。
    if flags.0 & DDCKEY_COLORSPACE != 0 && low != high {
        return Ok(Answer::new(DDERR_NOCOLORKEYHW));
    }
    state.table.surface_mut(this.0)?.key = Some(low);
    Ok(Answer::new(DD_OK))
}

/// 低い値と高い値を共にキーにした DDCOLORKEY を書いて DD_OK。宛先のキーと、決めていない転送元のキーは DDERR_NOCOLORKEY、ほかの旗は
/// DDERR_INVALIDPARAMS。
///
/// # Errors
///
/// 面でないか、書けない出力先なら扱わない使い方。
pub fn get_color_key(mut state: Surfaces<'_>, (this, flags, key): (ComObject, Flags, Va)) -> Result<Answer, Halt> {
    // 実機: 0 のフラグは DDERR_INVALIDPARAMS、キーを決めていなければ DDERR_NOCOLORKEY を返す (ddkey.golden)。
    let value = match flags.0 {
        DDCKEY_SRCBLT => state.table.surface(this.0)?.key,
        DDCKEY_DESTOVERLAY | DDCKEY_DESTBLT => None,
        _ => return Ok(Answer::new(DDERR_INVALIDPARAMS)),
    };
    let Some(value) = value else { return Ok(Answer::new(DDERR_NOCOLORKEY)) };
    state.put(key, &ColorKey { low: value, high: value }.bytes())?;
    Ok(Answer::new(DD_OK))
}

/// 面の色表の参照を一つ増やしてそのハンドルを書き、DD_OK。色表が無ければ DDERR_NOPALETTEATTACHED。
///
/// # Errors
///
/// 面でないか、書けない出力先なら扱わない使い方。
pub fn get_palette(mut state: Surfaces<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Some(palette) = state.table.surface(this.0)?.palette else { return Ok(Answer::new(DDERR_NOPALETTEATTACHED)) };
    // 実機: 受け取った色表の Release が 2 を返す。
    state.lend(out, ComObject(palette))?;
    Ok(Answer::new(DD_OK))
}

/// 色表 `this` の範囲 `first..first+count` の、PALETTEENTRY の位置。旗が 0 でないか、色数に収まる空でない範囲でなければ `None`
/// (実機は DDERR_INVALIDPARAMS)。
///
/// # Errors
///
/// 色表でなければ扱わない使い方。
pub fn entry_range(table: &mut Table, (this, flags, first, count): (ComObject, Flags, Index, DataLength)) -> Result<Option<Range<usize>>, Halt> {
    let colors = colors(table.palette_mut(this.0)?.caps);
    if flags.0 != 0 {
        return Ok(None);
    }
    Ok(span(colors, Run { first: first.0, count: count.0 }).map(|span| host_len(span.start)..host_len(span.end)))
}

/// 作ったときの DDPCAPS_* を書いて DD_OK。
///
/// # Errors
///
/// 色表でないか、書けない出力先なら扱わない使い方。
pub fn get_caps(mut state: Surfaces<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let caps = state.table.palette_mut(this.0)?.caps;
    state.put(out, &caps.to_le_bytes())?;
    Ok(Answer::new(DD_OK))
}

/// 範囲の PALETTEENTRY (DDPCAPS_8BITENTRIES なら項目ごとの 1 バイト) を書いて DD_OK。色数を超える範囲なら DDERR_INVALIDPARAMS。
///
/// # Errors
///
/// 色表でないか、書けない出力先なら扱わない使い方。
pub fn get_entries(mut state: Surfaces<'_>, (this, flags, base, count, entries): (ComObject, Flags, Index, DataLength, Va)) -> Result<Answer, Halt> {
    let Some(range) = entry_range(state.table, (this, flags, base, count))? else { return Ok(Answer::new(DDERR_INVALIDPARAMS)) };
    let outside = || Halt::Refused(DdrawCase::OtherDirectDrawKind.into());
    let bytes = match &state.table.palette_mut(this.0)?.entries {
        Entries::Colors(table) => table.get(range).ok_or_else(outside)?.concat(),
        Entries::Indices(table) => table.get(range).ok_or_else(outside)?.to_vec(),
    };
    state.put(entries, &bytes)?;
    Ok(Answer::new(DD_OK))
}

/// IDirectDrawPalette か IUnknown なら参照を増やして自らを返し DD_OK、他は E_FAIL。
///
/// # Errors
///
/// 色表でないか、触れられない番地なら扱わない使い方。
pub fn query_interface_palette(mut state: Surfaces<'_>, (this, iid, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    state.table.palette_mut(this.0)?;
    let wanted = state.read(iid, 16)?;
    // 実機: 知らない IID は E_NOINTERFACE でなく E_FAIL (ddobj.golden の pal-qi-bogus)。正しい IID に NULL の出力先は実機が壊れるので測っていない。
    if wanted != IID_PALETTE && wanted != IID_IUNKNOWN {
        return Ok(Answer::new(E_FAIL));
    }
    state.lend(out, this)?;
    Ok(Answer::new(DD_OK))
}

/// 作ってある色表なので DDERR_ALREADYINITIALIZED。
///
/// # Errors
///
/// 色表でなければ扱わない使い方。
pub fn initialize_palette(state: Surfaces<'_>, (this, _dd, _flags, _entries): (ComObject, ComObject, Flags, Va)) -> Result<Answer, Halt> {
    state.table.palette_mut(this.0)?;
    // 実機: 引数に関わらず 0x88760005 (ddobj.golden の pal-init-null)。
    Ok(Answer::new(DDERR_ALREADYINITIALIZED))
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
