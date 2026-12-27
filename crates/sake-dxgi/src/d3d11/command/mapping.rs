//! 遅延コンテキストの Map と Unmap、コマンドリストの旗。
use super::*;

/// 写した領域の中身を、番の全体へ書く命令にして記録する。
///
/// # 契約
/// - 拒む: 読めないか、資源の番が無ければ `End`
/// - 後: 列に書く命令が増える @test(sake::guests d3d11deferred::the_default_host_matches_windows)
pub(super) fn record_write(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, mapped: &Mapped<Va>) -> Result<(), End> {
    let len = usize::try_from(mapped.len).map_err(|_| state("写した領域の長さ"))?;
    let bytes = abi::read_vec(ctx.process(), ctx.env(), mapped.memory, len).or_unsupported(api, D3d11Case::BadPointer)?;
    let part = ctx.dll().resource_of(mapped.resource)?.part(mapped.sub).ok_or(state("資源の番が無い"))?;
    submit(ctx, api, context, Command::Write { to: mapped.resource, sub: mapped.sub, region: ([0; 3], part.level.size).into(), bytes })
}

/// 遅延コンテキストの Map。
///
/// # 契約
/// - 拒む: 資源でないか、旗があるか、書けない出力先なら `End`
/// - 後: 動的な資源の WRITE_DISCARD は新しい領域を、この列で捨てた後の WRITE_NO_OVERWRITE は同じ領域を書き、行と面の歩幅は 0。捨てる前の WRITE_NO_OVERWRITE は D3D11_ERROR_DEFERRED_CONTEXT_MAP_WITHOUT_INITIAL_DISCARD、他の写し方は E_INVALIDARG で、番地にだけ 0 を書く @test(sake::guests d3d11deferred::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 領域を確保した後で書けずに止まる
pub(in crate::d3d11) fn map_deferred(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, (resource, sub, kind, flags, out): (ComObject, Index, ValueType, Flags, Va)) -> Result<Reply, End> {
    if flags.0 != 0 {
        return Err(unsupported(api, D3d11Case::MapFlags));
    }
    let (id, found) = ctx.dll().resource(api, resource.0)?;
    let part = found.part(sub.0).filter(|_| found.usage == Usage::Dynamic && matches!(kind.0, DISCARD | NO_OVERWRITE) && allowed(MapTarget { shape: found.shape, usage: found.usage, cpu: found.cpu }, kind.0));
    let Some(part) = part else {
        put(ctx, api, out.get(), &0u32.to_le_bytes())?;
        return Ok(Reply::Return(E_INVALIDARG));
    };
    let [_, _, deep] = part.level.size;
    let len = part.level.bytes(deep).ok_or(state("番の大きさ"))?;
    let at = Sub { resource: id, sub: sub.0 };
    let memory = if kind.0 == NO_OVERWRITE {
        let Some(memory) = reopen(&mut ctx.dll_mut().recording(context)?.maps, at) else {
            put(ctx, api, out.get(), &0u32.to_le_bytes())?;
            return Ok(Reply::Return(MAP_WITHOUT_DISCARD));
        };
        memory
    } else {
        let Some(memory) = needs::allocate_surface(ctx, len)? else {
            return Ok(Reply::Return(E_OUTOFMEMORY));
        };
        discard(&mut ctx.dll_mut().recording(context)?.maps, at, memory, len);
        memory
    };
    put_words(ctx, api, out, [memory.get(), 0, 0])?;
    Ok(Reply::Return(S_OK))
}

/// 遅延コンテキストの Unmap。
///
/// # 契約
/// - 拒む: 読めなければ `End`
/// - 後: 写している領域があれば、その中身を書く命令を記録する @test(sake::guests d3d11deferred::the_default_host_matches_windows)
pub(in crate::d3d11) fn unmap_deferred(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, resource: ComObject, sub: Index) -> Result<Reply, End> {
    let (id, _) = ctx.dll().resource(api, resource.0)?;
    let open = close(&mut ctx.dll_mut().recording(context)?.maps, Sub { resource: id, sub: sub.0 });
    if let Some(mapped) = open {
        record_write(ctx, api, context, &mapped)?;
    }
    Ok(Reply::Return(0))
}

/// コマンドリストの主な面を書かずに返す (GetDevice などは装置の子の共通の方法)。
///
/// # 契約
/// - 拒む: コマンドリストでなければ `End`
/// - 後: 0 @test(sake::guests d3d11deferred::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn get_list_flags(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID3D11CommandList::GetContextFlags";
    let id = ctx.dll().id(API, this.0)?;
    if !matches!(&ctx.dll().object(id)?.kind, Kind::Child(Child::List(_))) {
        return Err(unsupported(API, D3d11Case::NotCommandList));
    }
    Ok(Reply::Return(0))
}
