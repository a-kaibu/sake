//! 面・色表・クリッパの結び付き: 色のキー、色表とクリッパを付けること、色表の色、クリッパのウィンドウと切り抜き列。

use super::surface::{E_FAIL, pixels_of};
use sake_ddraw_core::palette;
use sake_ddraw_core::sizes::{self};
use sake_num::{Absent, OrAbsent as _};
use sake::win::args::{ComObject, DataLength, Flags, Index};
use crate::ddraw::cases::DdrawCase;
use super::api::*;
use super::refs::{drop_ref, lend, retain, surface_version};
use sake_raster::surface::plane::Rect;
use sake_ddraw_core::creation::DDSCAPS2_MIPMAPSUBLEVEL;
use super::faces::SurfaceVersion;
use super::desc::{ColorKey, Layout};
use super::{ClipList, Entries, Kind, Palette};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::guest::{Va, host_len};
use sake::win::api::unsupported;
use sake::win::ole32::com::{IID_IUNKNOWN, guid};
use sake::win::args::Hwnd;
use sake::win::{Reply, state};

const E_NOINTERFACE: u32 = 0x8000_4002;
/// IDirectDrawClipper の IID。
const IID_CLIPPER: [u8; 16] = guid(0x6C14DB85_A733_11CE_A521_0020AF0BE560);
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
    let ColorKey { low, high } = ColorKey::read(&read_in(ctx, API, key.get(), ColorKey::LEN)?)?;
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

/// クリッパを付け (参照を一つ増やし) て DD_OK。NULL なら外す。外れた前のクリッパの参照は一つ減る。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn set_clipper(ctx: &mut Ctx<'_, '_, Ddraw>, (this, clipper): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::SetClipper";
    surface(ctx.dll(), API, this.0)?;
    // 実機: オフスクリーン面にも付けられる。NULL は外し、付け直しもできる (ddclip.golden)。
    if clipper.0 != 0 {
        clipper_mut(ctx.dll_mut(), API, clipper.0)?;
    }
    let previous = surface(ctx.dll(), API, this.0)?.clipper;
    if clipper.0 != 0 {
        retain(ctx, API, clipper.0)?;
    }
    if let Some(previous) = previous {
        drop_ref(ctx, previous)?;
    }
    surface_mut(ctx.dll_mut(), API, this.0)?.clipper = if clipper.0 == 0 { None } else { Some(clipper.0) };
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
    Ok(Reply::Return(DD_OK))
}

/// クリッパのウィンドウ (決めていなければ NULL) を書いて DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_hwnd(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::GetHWnd";
    // 実機: ウィンドウを決めていなければ NULL を書いて DD_OK。
    let hwnd = clipper_mut(ctx.dll_mut(), API, this.0)?.hwnd.map(|hwnd| hwnd.0).absent(Absent::Unset, 0);
    write_out(ctx, API, out.get(), &hwnd.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// クリッパのウィンドウをそれにして DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags, Hwnd)) -> Result<Reply, End>)]
pub(super) fn set_hwnd(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, hwnd): (ComObject, Flags, Hwnd)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::SetHWnd";
    if not_initialized(ctx.dll(), this.0) {
        return Ok(Reply::Return(CO_E_NOTINITIALIZED));
    }
    // 実機: NULL を渡すと、ウィンドウを外して DD_OK (ddcom.golden)。
    if flags.0 != 0 || (hwnd.0 != 0 && super::needs::window_of(ctx, Hwnd(hwnd.0)).is_none()) {
        return Err(unsupported(API, DdrawCase::OtherFlagsOrNotWindow));
    }
    clipper_mut(ctx.dll_mut(), API, this.0)?.hwnd = (hwnd.0 != 0).then_some(Hwnd(hwnd.0));
    Ok(Reply::Return(DD_OK))
}

/// クリッパの矩形をリストのものにして DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn set_clip_list(ctx: &mut Ctx<'_, '_, Ddraw>, (this, list, flags): (ComObject, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::SetClipList";
    if flags.0 != 0 {
        return Err(unsupported(API, DdrawCase::OtherFlags));
    }
    // 実機: NULL のリストは DD_OK (ddobj.golden の clip-setlist) — リストを外す。
    if list.get() == 0 {
        clipper_mut(ctx.dll_mut(), API, this.0)?.list = None;
        return Ok(Reply::Return(DD_OK));
    }
    let size = read_word(ctx, API, list.get())?;
    let kind = read_word(ctx, API, list.get().checked_add(4).ok_or(state("リストの番地"))?)?;
    let count = read_word(ctx, API, list.get().checked_add(8).ok_or(state("リストの番地"))?)?;
    if size != 32 || kind != 1 {
        return Err(unsupported(API, DdrawCase::RegionDataWrongHeaderOrType));
    }
    // RGNDATAHEADER の rcBound と、続く矩形の列。
    let length = sizes::region(count).ok_or(state("リストの大きさ"))?;
    let bytes = read_in(ctx, API, list.get(), length)?;
    // 頭の 16 バイトは読んだ語で、rcBound はその後。
    let (bound, rects) = bytes.as_chunks::<16>().0.get(1..).and_then(<[[u8; 16]]>::split_first).ok_or(state("リストの頭"))?;
    let rects = rects.iter().map(|rect| Rect::from_bytes(*rect)).collect();
    clipper_mut(ctx.dll_mut(), API, this.0)?.list = Some(ClipList { bound: Rect::from_bytes(*bound), rects });
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: クリッパでない、読めない IID か書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_INVALIDARG。IDirectDrawClipper か IUnknown なら参照を増やして自らを返し DD_OK、
///   他は E_NOINTERFACE @test(sake::guests ddobj::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn query_interface_clipper(ctx: &mut Ctx<'_, '_, Ddraw>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::QueryInterface";
    clipper_mut(ctx.dll_mut(), API, this.0)?;
    // 実機: NULL の出力先は E_INVALIDARG (ddobj.golden の clip-qi-null)。
    if out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let wanted = read_in(ctx, API, iid.get(), 16)?;
    if wanted != IID_CLIPPER && wanted != IID_IUNKNOWN {
        return Ok(Reply::Return(E_NOINTERFACE));
    }
    lend(ctx, API, out.get(), this.0)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: クリッパでなければ `End`
/// - 後: 作ってあるクリッパなので DDERR_ALREADYINITIALIZED (0x88760005) @test(sake::guests ddobj::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject, Flags)) -> Result<Reply, End>)]
pub(super) fn initialize_clipper(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _dd, _flags): (ComObject, ComObject, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::Initialize";
    if let Kind::Clipper(clipper) = kind_mut(ctx.dll_mut(), API, this.0)?
        && clipper.pending
    {
        clipper.pending = false;
        return Ok(Reply::Return(DD_OK));
    }
    clipper_mut(ctx.dll_mut(), API, this.0)?;
    // 実機: 引数に関わらず 0x88760005 (ddobj.golden の clip-init-null/dd)。
    Ok(Reply::Return(0x8876_0005))
}

/// # 契約
/// - 拒む: クリッパでない、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_INVALIDARG。1 を書いて DD_OK (実機: リストの無い新しいクリッパでも 1 — ddobj.golden) @test(sake::guests ddobj::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 書くために借りる
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn is_clip_list_changed(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::IsClipListChanged";
    clipper_mut(ctx.dll_mut(), API, this.0)?;
    if out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    write_out(ctx, API, out.get(), &1u32.to_le_bytes())?;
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

/// 出力が NULL なら大きさを、そうでなければ RGNDATA を書いて DD_OK。全体を囲む矩形も矩形も決めたとおり (実機: ddclip.golden の list)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_clip_list(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _rect, out, size): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::GetClipList";
    let Some(ClipList { bound, rects }) = clipper_mut(ctx.dll_mut(), API, this.0)?.list.clone() else {
        return Ok(Reply::Return(DDERR_NOCLIPLIST));
    };
    let count = u32::try_from(rects.len()).map_err(|_| state("矩形の数"))?;
    let needed = sizes::region(count).ok_or(state("リストの大きさ"))?;
    if out.get() == 0 {
        write_out(ctx, API, size.get(), &needed.to_le_bytes())?;
        return Ok(Reply::Return(DD_OK));
    }
    let header = sizes::region_header(count).ok_or(state("矩形の大きさ"))?;
    let mut bytes = sake::guest::le_bytes(header.as_slice());
    for rect in std::iter::once(&bound).chain(&rects) {
        bytes.extend_from_slice(&rect.bytes());
    }
    write_out(ctx, API, out.get(), &bytes)?;
    write_out(ctx, API, size.get(), &needed.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でないか書けない出力先なら `End`。クリッパを付けていなければ DDERR_NOCLIPPERATTACHED
/// - 後: 付けたクリッパの番地を書き、参照を一つ増やして DD_OK @test(sake::guests ddclipfree::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 書く途中か、書いた後で参照を増やせずに止まる
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_clipper(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetClipper";
    let Some(clipper) = surface(ctx.dll(), API, this.0)?.clipper else {
        return Ok(Reply::Return(DDERR_NOCLIPPERATTACHED));
    };
    lend(ctx, API, out.get(), clipper)?;
    Ok(Reply::Return(DD_OK))
}
