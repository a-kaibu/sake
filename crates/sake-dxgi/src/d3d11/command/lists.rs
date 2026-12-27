//! 遅延コンテキストとコマンドリストの方法。
use super::*;

/// ID3D11Device::CreateDeferredContext と、版 1・2・3 の装置の同じ方法。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 一つのスレッドの装置は DXGI_ERROR_INVALID_CALL、旗があれば E_INVALIDARG、出力先が NULL なら S_FALSE で何も書かない。他は参照 1 の遅延コンテキストを書いて S_OK @test(sake::guests d3d11deferred::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Flags, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_deferred_context(ctx: &mut Ctx<'_, '_, Dxgi>, (this, flags, out): (ComObject, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreateDeferredContext";
    let (device, found) = ctx.dll().device(API, this.0)?;
    if !found.multithread() {
        return Ok(Reply::Return(INVALID_CALL));
    }
    if flags.0 != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if out.get() == 0 {
        return Ok(Reply::Return(S_FALSE));
    }
    let addr = make(ctx, Kind::Child(Child::Deferred(Box::default())), vec![device], Vec::new())?;
    put(ctx, API, out.get(), &addr.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11DeviceContext::FinishCommandList。
///
/// # 契約
/// - 拒む: 文脈でないか、出力先が NULL か書けなければ `End`
/// - 後: 直ちの文脈は NULL を書いて DXGI_ERROR_INVALID_CALL。遅延コンテキストは、閉じていない写しも書く命令にして、記録した命令の列を書いて S_OK。写した領域は返し、`restore` が偽なら文脈の状態は初めのものになる @test(sake::guests d3d11deferred::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Bool32, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn finish_command_list(ctx: &mut Ctx<'_, '_, Dxgi>, (this, restore, out): (ComObject, Bool32, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::FinishCommandList";
    let context = ctx.dll().context(API, this.0)?;
    if out.get() == 0 {
        return Err(unsupported(API, D3d11Case::BadPointer));
    }
    if !ctx.dll().deferred(context)? {
        put(ctx, API, out.get(), &0u32.to_le_bytes())?;
        return Ok(Reply::Return(INVALID_CALL));
    }
    let maps = core::mem::take(&mut ctx.dll_mut().recording(context)?.maps);
    for mapped in maps {
        if mapped.open {
            record_write(ctx, API, context, &mapped)?;
        }
        ctx.free_pages(mapped.memory)?;
    }
    let device = ctx.dll().device_of(context)?;
    let commands = core::mem::take(&mut ctx.dll_mut().recording(context)?.commands);
    let addr = make(ctx, Kind::Child(Child::List(Rc::new(commands))), vec![device], Vec::new())?;
    put(ctx, API, out.get(), &addr.to_le_bytes())?;
    if restore.0 == 0 {
        forget_state(ctx, context)?;
    }
    Ok(Reply::Return(S_OK))
}

/// 文脈の状態を初めのものにする。
///
/// # 契約
/// - 拒む: 文脈でないか、物を手放せなければ `End`
/// - 後: 全ての口が空 @test(sake::guests d3d11deferred::the_default_host_matches_windows)
pub(super) fn forget_state(ctx: &mut Ctx<'_, '_, Dxgi>, context: Id) -> Result<(), End> {
    let held = ctx.dll_mut().pipeline_mut(context)?.clear();
    held.into_iter().try_for_each(|id| let_go(ctx, id))
}

/// ID3D11DeviceContext::ExecuteCommandList。
///
/// # 契約
/// - 拒む: 文脈とコマンドリストでないか、命令を行えなければ `End`
/// - 後: 直ちの文脈は列の命令を順に行い、遅延コンテキストは列の命令を記録する。`restore` が偽なら、その文脈の状態は初めのものになる @test(sake::guests d3d11deferred::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Bool32)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn execute_command_list(ctx: &mut Ctx<'_, '_, Dxgi>, (this, list, restore): (ComObject, ComObject, Bool32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::ExecuteCommandList";
    let context = ctx.dll().context(API, this.0)?;
    let id = ctx.dll().id(API, list.0)?;
    let Kind::Child(Child::List(commands)) = &ctx.dll().object(id)?.kind else {
        return Err(unsupported(API, D3d11Case::NotCommandList));
    };
    let commands = Rc::clone(commands);
    for command in commands.iter() {
        submit(ctx, API, context, command.clone())?;
    }
    if restore.0 == 0 {
        forget_state(ctx, context)?;
    }
    Ok(Reply::Return(0))
}
