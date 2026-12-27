//! 四つの Draw の呼び出し。

use super::*;

/// IDirect3DDevice8::DrawPrimitive。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、[`planned`]・[`stream`]・[`draw_stream`] の拒む描画なら `End`
/// - 後: 流れ 0 の `start` 番からの頂点を描いて D3D_OK。描くものが無くても D3D_OK @test(sake::guests d3d8draw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ValueType, Index, DataLength)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn draw_primitive(ctx: &mut Ctx<'_, '_, D3d8>, (this, kind, start, count): (ComObject, ValueType, Index, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::DrawPrimitive";
    let Some(planned) = planned(ctx.dll(), API, this.0, (kind.0, count.0))? else {
        return Ok(Reply::Return(D3D_OK));
    };
    let order = planned.0.run(start.0).map_err(|refusal| refused(API, refusal))?;
    Ok(Reply::Return(draw_stream(ctx, API, this.0, planned, Streams::Bound, &order)?))
}

/// IDirect3DDevice8::DrawIndexedPrimitive。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、番号のバッファを据えていないか、番号がその外か、[`planned`]・[`stream`]・[`draw_stream`] の拒む描画なら `End`
/// - 後: 番号のバッファの `start` 番からの番号に、SetIndices の足す番号を足した頂点を描いて D3D_OK。描くものが無いか、頂点を CPU で処理する装置で頂点の数 `used` が 0 なら、何も描かず D3D_OK @test(sake::guests d3d8draw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ValueType, Index, DataLength, Index, DataLength)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn draw_indexed_primitive(ctx: &mut Ctx<'_, '_, D3d8>, (this, kind, _least, used, start, count): (ComObject, ValueType, Index, DataLength, Index, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::DrawIndexedPrimitive";
    let Some(planned) = planned(ctx.dll(), API, this.0, (kind.0, count.0))? else {
        return Ok(Reply::Return(D3D_OK));
    };
    let state = &ctx.dll().device(API, this.0)?.state;
    if is_skipped(state, used.0) {
        return Ok(Reply::Return(D3D_OK));
    }
    let (indices, base) = (state.word(Key::Indices, 0), state.word(Key::Indices, 1));
    let outside = || unsupported(API, D3d8Case::DrawVertex);
    if indices == 0 {
        return Err(outside());
    }
    let buffer = ctx.dll().buffer(API, indices)?;
    let (from, length, format) = (buffer.base.get(), buffer.length, buffer.form);
    let width = indices::width(format).ok_or_else(outside)?;
    let (skip, len) = index_range(width, Indices { start: start.0, count: planned.0.vertices(), length }).map_err(|refusal| refused(API, refusal))?;
    let mut order = read_indices(ctx, API, Past { base: from, skip }.checked().ok_or_else(outside)?, len, width)?;
    rebase(&mut order, base);
    Ok(Reply::Return(draw_stream(ctx, API, this.0, planned, Streams::Bound, &order)?))
}

/// IDirect3DDevice8::DrawPrimitiveUP。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、頂点の番地が 0 か、[`planned`]・[`draw_stream`] の拒む描画なら `End`
/// - 後: ゲストのメモリの `from` から `stride` バイトおきの頂点を描き、流れ 0 を外して D3D_OK。描くものが無くても流れは外れる @test(sake::guests d3d8draw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ValueType, DataLength, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn draw_primitive_up(ctx: &mut Ctx<'_, '_, D3d8>, (this, kind, count, from, stride): (ComObject, ValueType, DataLength, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::DrawPrimitiveUP";
    let answer = match planned(ctx.dll(), API, this.0, (kind.0, count.0))? {
        Some(_) if from.get() == 0 => return Err(unsupported(API, D3d8Case::DrawVertex)),
        Some(planned) => {
            let order: Vec<u32> = (0..planned.0.vertices()).collect();
            draw_stream(ctx, API, this.0, planned, Streams::User(Stream { base: from.get(), stride: stride.0, length: None }), &order)?
        }
        None => D3D_OK,
    };
    set_value(ctx, API, this.0, Key::Stream(0), vec![0, 0])?;
    Ok(Reply::Return(answer))
}

/// IDirect3DDevice8::DrawIndexedPrimitiveUP。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、頂点か番号の番地が 0 か、番号でない形式か、[`planned`]・[`draw_stream`] の拒む描画なら `End`
/// - 後: ゲストのメモリの頂点と番号で描き、流れ 0 と番号のバッファを外して D3D_OK。描くものが無いか、頂点を CPU で処理する装置で頂点の数 `used` が 0 なら描かない @test(sake::guests d3d8draw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ValueType, Index, DataLength, DataLength, Va, D3dFormat, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn draw_indexed_primitive_up(ctx: &mut Ctx<'_, '_, D3d8>, (this, kind, _least, used, count, indices, format, from, stride): (ComObject, ValueType, Index, DataLength, DataLength, Va, D3dFormat, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::DrawIndexedPrimitiveUP";
    let skipped = is_skipped(&ctx.dll().device(API, this.0)?.state, used.0);
    let answer = match planned(ctx.dll(), API, this.0, (kind.0, count.0))?.filter(|_| !skipped) {
        Some(_) if from.get() == 0 || indices.get() == 0 => return Err(unsupported(API, D3d8Case::DrawVertex)),
        Some(planned) => {
            let width = indices::width(format.0).ok_or(unsupported(API, D3d8Case::DrawVertex))?;
            let (_, len) = index_range(width, Indices { start: 0, count: planned.0.vertices(), length: u32::MAX }).map_err(|refusal| refused(API, refusal))?;
            let order = read_indices(ctx, API, indices.get(), len, width)?;
            draw_stream(ctx, API, this.0, planned, Streams::User(Stream { base: from.get(), stride: stride.0, length: None }), &order)?
        }
        None => D3D_OK,
    };
    set_value(ctx, API, this.0, Key::Stream(0), vec![0, 0])?;
    set_value(ctx, API, this.0, Key::Indices, vec![0, 0])?;
    Ok(Reply::Return(answer))
}
