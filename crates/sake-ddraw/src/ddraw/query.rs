//! DirectDraw の照会 — GetCaps・GetDisplayMode・GetFourCCCodes。どの版からも同じ関数を使い、記述の形と渡す面の版だけが違う。
//!
//! 実機の測定: GetCaps は DDCAPS の大きさが 0x13c・0x16c・0x17c のときだけ成功し、NULL や
//! 大きさ欄の合わない構造は E_INVALIDARG (ddcaps.golden)。能力の値は参照機の答えを写す。
//! GetDisplayMode は参照機の表示 (2560×1440・32bpp) を答える。GetFourCCCodes は DD_OK で個数を変えない。

mod display;
mod identity;
pub use sake_ddraw_core::faces::DescForm;
pub(super) use display::{mode_desc, get_display_mode, get_monitor_frequency, get_scan_line, get_vertical_blank_status};
pub(super) use identity::{get_caps, get_device_identifier};

use crate::ddraw::faces::Interfaced as _;
use sake_ddraw_core::listing::Row;
use sake_ddraw_core::caps;
use sake_ddraw_core::listing;
use sake::guest::Va;
use sake_num::{Absent, OrAbsent as _};
use sake::win::args::{ComObject, DataLength, Flags, Hdc, Millis};
use crate::ddraw::cases::DdrawCase;
use super::api::{DD_OK, DDERR_NOTFOUND, E_INVALIDARG, CO_E_NOTINITIALIZED, device, device_mut, kind_mut, laid_out, not_initialized, read_word, surface, write_out};
use super::faces::{DrawVersion, SurfaceVersion};
use super::refs::{draw_version, lend, new_object, surface_face};
use super::refs::core_of;
use super::{Chain, DDSCAPS_PRIMARYSURFACE, Kind};
use sake_gdi32::Lent;
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::api::unsupported;
use sake::win::Reply;

/// 主面は写せない。
const DDERR_CANTDUPLICATE: u32 = 0x8876_0247;

/// モードの記述の 0 でない語の位置と値。実機の配置 (ddrate.golden)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 大きさ・旗 0x4100e・縦横・行のバイト数・周波数と、色のマスクのある画素の形式。位置は小さい順 @kani(ddraw_mode_words) @test(sake::guests ddrate::the_default_host_matches_windows)
pub(super) const fn mode_words((width, height, bpp): (u32, u32, u32), rate: u32, form: DescForm) -> [(usize, u32); 12] {
    [
        (0, form.size()),
        (4, 0x4100e),
        (8, height),
        (12, width),
        (16, listing::row_bytes(Row { width, bpp })),
        (24, rate),
        (0x48, 0x20),
        (0x4c, 0x40),
        (0x54, bpp),
        (0x58, 0x00ff_0000),
        (0x5c, 0x0000_ff00),
        (0x60, 0x0000_00ff),
    ]
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機どおり DD_OK。個数は呼んだ側の値のまま @test(sake::guests ddcaps::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_four_cc_codes(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _count, _codes): (ComObject, Va, Va)) -> Result<Reply, End> {
    device(ctx.dll(), "IDirectDraw7::GetFourCCCodes", this.0)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機の答え — caps に 0x1000 (DDSCAPS_TEXTURE) があれば total 0xffff0000・free 0xff1e0000、
///   なければ total 0xc0000000・free 0xbf1f0000 を書いて DD_OK @test(sake::guests ddenum::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_available_vid_mem(ctx: &mut Ctx<'_, '_, Ddraw>, (this, caps, total, free): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetAvailableVidMem";
    device(ctx.dll(), API, this.0)?;
    let caps_word = read_word(ctx, API, caps.get())?;
    // 実機 (ddenum.golden): free は total よりちょうど 0xe10000 少ない。
    let (total_v, free_v) = if caps_word & 0x1000 != 0 { (0xffff_0000_u32, 0xff1e_0000_u32) } else { (0xc000_0000_u32, 0xbf1f_0000_u32) };
    write_out(ctx, API, total.get(), &total_v.to_le_bytes())?;
    write_out(ctx, API, free.get(), &free_v.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でない、書けない出力先なら `End`
/// - 後: 主面が無ければ面を書かず DDERR_NOTFOUND。あれば参照を一つ足して書いて DD_OK。渡す版は、IDirectDraw7・4 なら同じ番号の版、前の版なら主面を作った版 @test(sake::guests ddquery::the_default_host_matches_windows) @test(sake::guests ddrefs::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_gdi_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetGDISurface";
    let Some(primary) = device(ctx.dll(), API, this.0)?.primary else { return Ok(Reply::Return(DDERR_NOTFOUND)) };
    let version = draw_version(ctx.dll(), API, this.0)?;
    let face = if version.held() { surface_face(ctx, API, primary, version.surface())? } else { primary };
    lend(ctx, API, out.get(), face)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機 (主面の無い・排他でない状態) は 0x887600ff @test(sake::guests ddquery::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn flip_to_gdi_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    device(ctx.dll(), "IDirectDraw7::FlipToGDISurface", this.0)?;
    Ok(Reply::Return(0x8876_00ff))
}

/// GetDC の DC `hdc` を開いている面。
///
/// # 契約
/// - 拒む: どの面も `hdc` を開いていなければ `None`
/// - 後: 面の本体の番地 @test(sake::guests ddfaces::the_default_host_matches_windows)
fn surface_of_dc(ddraw: &Ddraw, hdc: u32) -> Option<u32> {
    for (at, object) in &ddraw.objects {
        if let Kind::Surface(surface) = &object.kind
            && surface.dc.as_ref().map(Lent::handle) == Some(hdc)
        {
            return Some(*at);
        }
    }
    None
}

/// # 契約
/// - 拒む: DirectDraw 本体でない、書けない出力先なら `End`
/// - 後: NULL の出力先は E_INVALIDARG、GetDC の DC でなければ NULL を書いて DDERR_NOTFOUND。面の [`super::faces::DrawVersion::of_dc_surface`] の版に参照を一つ足して書いて DD_OK @test(sake::guests ddquery::the_default_host_matches_windows) @test(sake::guests ddfaces::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Hdc, Va)) -> Result<Reply, End>)]
pub(super) fn get_surface_from_dc(ctx: &mut Ctx<'_, '_, Ddraw>, (this, hdc, out): (ComObject, Hdc, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetSurfaceFromDC";
    let version = draw_version(ctx.dll(), API, this.0)?.of_dc_surface();
    if out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let Some(core) = surface_of_dc(ctx.dll(), hdc.0) else {
        write_out(ctx, API, out.get(), &[0; 4])?;
        return Ok(Reply::Return(DDERR_NOTFOUND));
    };
    let face = surface_face(ctx, API, core, version)?;
    lend(ctx, API, out.get(), face)?;
    Ok(Reply::Return(DD_OK))
}

/// ddraw.dll の関数 GetSurfaceFromDC: DC の面と、面の DirectDraw の表示の装置の DC。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`。オブジェクトが尽きれば `Limit`
/// - 後: `out` が NULL なら E_INVALIDARG、`device_dc` が NULL なら面へ NULL を書いて E_INVALIDARG、GetDC の DC でなければ両方へ NULL を書いて DDERR_NOTFOUND。
///   ほかは IDirectDrawSurface に参照を一つ足して書き、画面の DC を書いて DD_OK @test(sake::guests ddrefs::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
/// - 順序: 画面の DC を用意してから面を渡す
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (Hdc, Va, Va)) -> Result<Reply, End>)]
pub(super) fn surface_from_dc(ctx: &mut Ctx<'_, '_, Ddraw>, (hdc, out, device_dc): (Hdc, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GetSurfaceFromDC";
    if out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if device_dc.get() == 0 {
        write_out(ctx, API, out.get(), &[0; 4])?;
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let Some(core) = surface_of_dc(ctx.dll(), hdc.0) else {
        write_out(ctx, API, out.get(), &[0; 4])?;
        write_out(ctx, API, device_dc.get(), &[0; 4])?;
        return Ok(Reply::Return(DDERR_NOTFOUND));
    };
    let maker = surface(ctx.dll(), API, core)?.owner.face;
    let known = device(ctx.dll(), API, maker)?.screen_dc;
    let screen = match known {
        Some(screen) => screen,
        None => super::needs::screen_dc(ctx)?.0,
    };
    device_mut(ctx.dll_mut(), API, maker)?.screen_dc = Some(screen);
    let face = surface_face(ctx, API, core, SurfaceVersion::First)?;
    lend(ctx, API, out.get(), face)?;
    write_out(ctx, API, device_dc.get(), &screen.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 作ってあるオブジェクトなので DDERR_ALREADYINITIALIZED (0x88760005) @test(sake::guests ddrest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn initialize_dd(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _guid): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::Initialize";
    if not_initialized(ctx.dll(), this.0) {
        let core = core_of(ctx.dll(), this.0);
        if let Kind::Device(device) = kind_mut(ctx.dll_mut(), API, core)? {
            device.pending = false;
        }
        return Ok(Reply::Return(DD_OK));
    }
    device(ctx.dll(), API, this.0)?;
    // 実機: GUID に関わらず 0x88760005 (ddrest.golden)。
    Ok(Reply::Return(0x8876_0005))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 排他でなければ DDERR_NOEXCLUSIVEMODE (0x887600e1)。排他なら縮めるものの無いエミュレーションでは DD_OK @test(sake::guests ddrest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn compact(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::Compact";
    // 実機: 排他でないとき 0x887600e1 (ddrest.golden)。
    if device(ctx.dll(), API, this.0)?.exclusive {
        Ok(Reply::Return(DD_OK))
    } else {
        Ok(Reply::Return(0x8876_00e1))
    }
}

/// # 契約
/// - 拒む: DirectDraw 本体か面でない、読めない引数か書けない出力先、深度の面の付いた面か、Flip の連鎖の裏の面か、下の段なら `End`
/// - 後: 面か出力先が NULL なら E_INVALIDARG、主面なら DDERR_CANTDUPLICATE。面の写し ([`super::Surface::duplicate`]) を、呼んだ版で作って DD_OK @test(sake::guests ddrefs::the_default_host_matches_windows) @test(sake::guests ddrest::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 面を作った後や番地を書く途中で止まる @test(sake::guests ddrest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn duplicate_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, surf, out): (ComObject, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::DuplicateSurface";
    device(ctx.dll(), API, this.0)?;
    if surf.0 == 0 || out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let version = draw_version(ctx.dll(), API, this.0)?.surface();
    let original = surface(ctx.dll(), API, surf.0)?;
    if original.is(DDSCAPS_PRIMARYSURFACE) {
        return Ok(Reply::Return(DDERR_CANTDUPLICATE));
    }
    if !original.links.all().is_empty() || matches!(original.chain, Chain::Back { .. } | Chain::Part { .. }) {
        return Err(unsupported(API, DdrawCase::DuplicateWithAttachments));
    }
    let copy = original.duplicate(this.0, version);
    let addr = new_object(ctx, version.interface(), Kind::Surface(Box::new(copy)))?;
    write_out(ctx, API, out.get(), &addr.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 排他でなければ 0x887602b4 @test(sake::guests ddrest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(super) fn start_mode_test(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _modes, _count, _flags): (ComObject, Va, DataLength, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::StartModeTest";
    // 実機: 排他でないとき NULL でも flags でも 0x887602b4 (ddrest.golden)。排他での試験は測っていない。
    if device(ctx.dll(), API, this.0)?.exclusive {
        return Err(unsupported(API, DdrawCase::ExclusiveTestMode));
    }
    Ok(Reply::Return(0x8876_02b4))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 排他でなければ E_INVALIDARG で timeout を変えない @test(sake::guests ddrest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags, Millis)) -> Result<Reply, End>)]
pub(super) fn evaluate_mode(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _flags, _timeout): (ComObject, Flags, Millis)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::EvaluateMode";
    // 実機: 排他でないとき flags 0 でも 1 でも E_INVALIDARG、timeout は変わらない (ddrest.golden)。排他での評価は測っていない。
    if device(ctx.dll(), API, this.0)?.exclusive {
        return Err(unsupported(API, DdrawCase::ExclusiveEvaluate));
    }
    Ok(Reply::Return(E_INVALIDARG))
}
