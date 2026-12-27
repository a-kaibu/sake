//! Begin から End までの描画。

use super::*;

/// IDirect3DDevice2・3::Begin。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Flags, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn begin(ctx: &mut Ctx<'_, '_, Ddraw>, (this, kind, form, flags): (ComObject, ValueType, Flags, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::Begin";
    let core = core_of(ctx.dll(), this.0);
    let fvf = fvf_of(ctx.dll(), API, core, form.0)?;
    start(ctx.dll_mut(), API, core, flags.0, Batch { kind: kind.0, fvf, count: 0, bytes: Vec::new(), picks: None, flags: flags.0 })
}

/// IDirect3DDevice2・3::BeginIndexed。頂点はこの時に読み、索引を Index で集める。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Flags, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn begin_indexed(ctx: &mut Ctx<'_, '_, Ddraw>, (this, kind, form, vertices, count, flags): (ComObject, ValueType, Flags, Va, DataLength, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::BeginIndexed";
    let core = core_of(ctx.dll(), this.0);
    let fvf = fvf_of(ctx.dll(), API, core, form.0)?;
    let size = Run { count: count.0, stride: fvf_stride(fvf) }.bytes().ok_or(unsupported(API, DdrawCase::OtherEarlyState))?;
    let bytes = read_in(ctx, API, vertices.get(), size)?;
    start(ctx.dll_mut(), API, core, flags.0, Batch { kind: kind.0, fvf, count: count.0, bytes, picks: Some(Vec::new()), flags: flags.0 })
}

/// 組を始める。End の前の二度目は DD_OK で始め直す (guest/d3d6pair.golden の scene)。頂点や索引を足した後の二度目は測っていない。
pub(in crate::ddraw) fn start(ddraw: &mut Ddraw, api: &'static str, core: u32, flags: u32, batch: Batch) -> Result<Reply, End> {
    let early = any_early_mut(ddraw, api, core)?;
    let filled = early.batch.as_ref().is_some_and(|open| match open.picks.as_ref() {
        Some(picks) => !picks.is_empty(),
        None => open.count != 0,
    });
    if flags & !FLAGS != 0 || filled {
        return Err(unsupported(api, DdrawCase::OtherEarlyState));
    }
    early.batch = Some(batch);
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DDevice2・3::Vertex。組の外では E_INVALIDARG (guest/d3d6pair.golden の vertex)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn vertex(ctx: &mut Ctx<'_, '_, Ddraw>, (this, given): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::Vertex";
    let core = core_of(ctx.dll(), this.0);
    let Some(batch) = &any_early(ctx.dll(), API, core)?.batch else { return Ok(Reply::Return(E_INVALIDARG)) };
    if batch.picks.is_some() {
        return Err(unsupported(API, DdrawCase::OtherEarlyState));
    }
    let size = fvf_stride(batch.fvf);
    let bytes = read_in(ctx, API, given.get(), size)?;
    gather(any_early_mut(ctx.dll_mut(), API, core)?, &bytes);
    Ok(Reply::Return(DD_OK))
}

/// 開いている組に、頂点一つ分のバイト `bytes` を足す。
pub(in crate::ddraw) fn gather(early: &mut Early, bytes: &[u8]) {
    if let Some(batch) = &mut early.batch {
        batch.count = batch.count.saturating_add(1);
        batch.bytes.extend_from_slice(bytes);
    }
}

/// IDirect3DDevice2・3::Index。索引は WORD。組の外では E_INVALIDARG。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Number)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn index(ctx: &mut Ctx<'_, '_, Ddraw>, (this, value): (ComObject, Number)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::Index";
    let core = core_of(ctx.dll(), this.0);
    let Some(batch) = &mut any_early_mut(ctx.dll_mut(), API, core)?.batch else { return Ok(Reply::Return(E_INVALIDARG)) };
    let Some(picks) = &mut batch.picks else { return Err(unsupported(API, DdrawCase::OtherEarlyState)) };
    picks.push(low_half(value.0));
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DDevice2・3::End。集めた頂点を DrawPrimitive と同じに描く。組の外と、何も集めていない組は E_INVALIDARG。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn end(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags): (ComObject, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::End";
    let core = core_of(ctx.dll(), this.0);
    let taken = any_early_mut(ctx.dll_mut(), API, core)?.batch.take();
    if flags.0 != 0 {
        return Err(unsupported(API, DdrawCase::OtherEarlyState));
    }
    let Some(Batch { kind, fvf, mut count, mut bytes, picks, flags: begun }) = taken else { return Ok(Reply::Return(E_INVALIDARG)) };
    let submitted = count;
    let mut unused = Vec::new();
    if let Some(picks) = picks {
        // 索引の並びは、索引の指す頂点を並べた描画と同じ。
        let Some(topology) = Topology::of(kind) else { return Err(unsupported(API, DdrawCase::OtherEarlyState)) };
        count = u32::clamped(picks.len());
        if Reading::drawn(topology, count) > count || topology == Topology::Points {
            return Err(unsupported(API, DdrawCase::OtherEarlyState));
        }
        let stride = usize::clamped(fvf_stride(fvf));
        let named: Vec<u8> = picks.iter().flat_map(|pick| pick.to_le_bytes()).collect();
        let whole: Vec<&[u8]> = bytes.chunks_exact(stride.max(1)).collect();
        unused = unpicked(&whole, &named).concat();
        bytes = gathered((&bytes, &picks), stride).ok_or(unsupported(API, DdrawCase::IndexBeyondVertices))?;
    }
    if count == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if let Some(error) = ready(ctx.dll_mut(), API, core, fvf, begun)? {
        return Ok(Reply::Return(error));
    }
    let drawn = draw_bytes(ctx, API, core, (kind, fvf, count), (&bytes, &unused))?;
    counted(ctx.dll_mut(), core, submitted, drawn)
}
