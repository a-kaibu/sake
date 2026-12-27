//! オーバーレイと、面が持たない操作の方法。

use super::*;

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 作ってある面なので DDERR_ALREADYINITIALIZED (0x88760005) @test(sake::guests ddrest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn initialize_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _dd, _desc): (ComObject, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::Initialize";
    surface(ctx.dll(), API, this.0)?;
    // 実機: 引数に関わらず 0x88760005 (ddrest.golden)。
    Ok(Reply::Return(0x8876_0005))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 記述の差し替えは測っていない。NULL か flags のある引数は E_INVALIDARG @test(sake::guests ddrest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_surface_desc(ctx: &mut Ctx<'_, '_, Ddraw>, (this, desc, flags): (ComObject, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::SetSurfaceDesc";
    surface(ctx.dll(), API, this.0)?;
    if desc.get() == 0 || flags.0 != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Err(unsupported(API, DdrawCase::ReplaceDescription))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 実機は E_NOTIMPL (0x80004001) — 古い規格の名残 @test(sake::guests ddrest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn blt_batch(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _batch, _count, _flags): (ComObject, Va, DataLength, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::BltBatch";
    surface(ctx.dll(), API, this.0)?;
    Ok(Reply::Return(0x8000_4001))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: オーバレイでない面なので E_INVALIDARG @test(sake::guests ddrest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn add_overlay_dirty_rect(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _rect): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::AddOverlayDirtyRect";
    surface(ctx.dll(), API, this.0)?;
    Ok(Reply::Return(E_INVALIDARG))
}

/// # 契約
/// - 拒む: 面でない、書けない出力先なら `End`
/// - 後: オーバレイでない面なので 0x88760244。x と y には 0 を書く @test(sake::guests ddrest::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 書くために借りる
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_overlay_position(ctx: &mut Ctx<'_, '_, Ddraw>, (this, x, y): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetOverlayPosition";
    surface(ctx.dll(), API, this.0)?;
    // 実機: 失敗でも x と y に 0 を書く (ddrest.golden の gop-xy)。
    write_out(ctx, API, x.get(), &0u32.to_le_bytes())?;
    write_out(ctx, API, y.get(), &0u32.to_le_bytes())?;
    Ok(Reply::Return(0x8876_0244))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: オーバレイでない面なので 0x88760244 @test(sake::guests ddrest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Coord, Coord)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_overlay_position(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _x, _y): (ComObject, Coord, Coord)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::SetOverlayPosition";
    surface(ctx.dll(), API, this.0)?;
    Ok(Reply::Return(0x8876_0244))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 呼び返しが NULL か flags が 3 を超えれば E_INVALIDARG。オーバレイの無い列挙は一度も呼ばず DD_OK @test(sake::guests ddrest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags, Param, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn enum_overlay_z_orders(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, _context, callback): (ComObject, Flags, Param, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::EnumOverlayZOrders";
    surface(ctx.dll(), API, this.0)?;
    // 実機: flags 4 は E_INVALIDARG (ddrest.golden)。0 から 3 が正しい範囲。
    if callback.get() == 0 || flags.0 > 3 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // オーバレイの面はまだ無い — 一度も呼ばず DD_OK。
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 引数の NULL は E_INVALIDARG @test(sake::guests ddrest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject, ComObject, ComObject, Flags, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn update_overlay(ctx: &mut Ctx<'_, '_, Ddraw>, (this, src, dst, _dstsurf, flags, _fx): (ComObject, ComObject, ComObject, ComObject, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::UpdateOverlay";
    surface(ctx.dll(), API, this.0)?;
    if src.0 == 0 || dst.0 == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let _ = flags;
    Err(unsupported(API, DdrawCase::OverlayInUse))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: flags 0 なら、ビデオメモリの面は DD_OK、システムメモリの面は E_NOTIMPL。ほかの旗は E_INVALIDARG @test(sake::guests ddrest::the_default_host_matches_windows) @test(sake::guests ddslots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn update_overlay_display(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags): (ComObject, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::UpdateOverlayDisplay";
    let video = surface(ctx.dll(), API, this.0)?.is(DDSCAPS_VIDEOMEMORY);
    Ok(Reply::Return(match (flags.0, video) {
        (0, true) => DD_OK,
        (0, false) => E_NOTIMPL,
        (1.., _) => E_INVALIDARG,
    }))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: オーバレイでない面なので 0x88760244 @test(sake::guests ddrest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn update_overlay_z_order(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _flags, _ref): (ComObject, Flags, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::UpdateOverlayZOrder";
    surface(ctx.dll(), API, this.0)?;
    Ok(Reply::Return(0x8876_0244))
}
