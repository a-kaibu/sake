//! Draw の呼び出し。
use super::*;

/// ID3D11DeviceContext::Draw。
///
/// # 契約
/// - 拒む: 文脈でないか、答えを確かめていない結び付きなら `End`
/// - 後: 並んだ頂点の三角形を描いた @test(sake::guests d3d11draw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる。中身は変えない
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Index)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn draw_vertices(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, first): (ComObject, DataLength, Index)) -> Result<Reply, End> {
    draw(ctx, "ID3D11DeviceContext::Draw", this, Call { count: count.0, order: Order::Run(first.0), instances: Instances::ONE })
}

/// ID3D11DeviceContext::DrawIndexed。
///
/// # 契約
/// - 拒む: 文脈でないか、答えを確かめていない結び付きなら `End`
/// - 後: 番号のバッファの頂点の三角形を描いた @test(sake::guests d3d11draw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる。中身は変えない
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Index, Offset)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn draw_indexed(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, first, more): (ComObject, DataLength, Index, Offset)) -> Result<Reply, End> {
    draw(ctx, "ID3D11DeviceContext::DrawIndexed", this, Call { count: count.0, order: Order::Listed(first.0, more.0), instances: Instances::ONE })
}

/// ID3D11DeviceContext::DrawInstanced。
///
/// # 契約
/// - 拒む: 文脈でないか、答えを確かめていない結び付きなら `End`
/// - 後: インスタンスごとに三角形を描いた @test(sake::guests d3d11instance::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Number, Index, Index)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn draw_instanced(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, instances, first, instance): (ComObject, DataLength, Number, Index, Index)) -> Result<Reply, End> {
    let instances = Instances { count: instances.0, first: instance.0 };
    draw(ctx, "ID3D11DeviceContext::DrawInstanced", this, Call { count: count.0, order: Order::Run(first.0), instances })
}

/// ID3D11DeviceContext::DrawIndexedInstanced。
///
/// # 契約
/// - 拒む: 文脈でないか、答えを確かめていない結び付きなら `End`
/// - 後: インスタンスごとに番号の三角形を描いた @test(sake::guests d3d11instance::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Number, Index, Offset, Index)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn draw_indexed_instanced(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, instances, first, more, instance): (ComObject, DataLength, Number, Index, Offset, Index)) -> Result<Reply, End> {
    let instances = Instances { count: instances.0, first: instance.0 };
    draw(ctx, "ID3D11DeviceContext::DrawIndexedInstanced", this, Call { count: count.0, order: Order::Listed(first.0, more.0), instances })
}

/// 間接の描画を記録するか行う。
///
/// # 契約
/// - 拒む: 文脈かバッファでなければ `End`
/// - 後: 引数のバッファの中身の描画を頼んだ @test(sake::guests d3d11instance::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
pub(super) fn indirect(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (this, buffer, offset): (ComObject, ComObject, Index), listed: bool) -> Result<Reply, End> {
    let context = ctx.dll().context(api, this.0)?;
    let (arguments, _) = ctx.dll().resource(api, buffer.0)?;
    if ctx.dll().detached(context)? {
        return Ok(Reply::Return(0));
    }
    let command = Command::Indirect { pipeline: Box::new(ctx.dll().pipeline(context)?.clone()), arguments, offset: offset.0, listed };
    submit(ctx, api, context, command)?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::DrawInstancedIndirect。
///
/// # 契約
/// - 拒む: 文脈かバッファでなければ `End`
/// - 後: 引数のバッファの 4 語の描画をした @test(sake::guests d3d11instance::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Index)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn draw_instanced_indirect(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Index)) -> Result<Reply, End> {
    indirect(ctx, "ID3D11DeviceContext::DrawInstancedIndirect", args, false)
}

/// ID3D11DeviceContext::DrawIndexedInstancedIndirect。
///
/// # 契約
/// - 拒む: 文脈かバッファでなければ `End`
/// - 後: 引数のバッファの 5 語の描画をした @test(sake::guests d3d11instance::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Index)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn draw_indexed_instanced_indirect(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Index)) -> Result<Reply, End> {
    indirect(ctx, "ID3D11DeviceContext::DrawIndexedInstancedIndirect", args, true)
}

/// 引数のバッファ `arguments` の位置 `offset` を読んで描く (実行する時の中身を読む)。
///
/// # 契約
/// - 拒む: 引数のバッファの旗が無いか、位置が 4 の倍数でないか、語がバッファに収まらなければ `End`
/// - 後: 読んだ引数の描画をした @test(sake::guests d3d11instance::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
pub(in crate::d3d11) fn render_indirect(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, arguments: Id, (offset, listed): (u32, bool)) -> Result<(), End> {
    let refused = || unsupported(api, D3d11Case::DrawVertices);
    let len = Arguments { misc: ctx.dll().resource_of(arguments)?.misc, offset, listed }.read_len().ok_or_else(refused)?;
    let bytes = part(ctx, arguments, Span { offset, len })?;
    let read = Indirect::read(listed, &bytes).ok_or_else(refused)?;
    let order = if listed { Order::Listed(read.start, read.base) } else { Order::Run(read.start) };
    render(ctx, api, context, Call { count: read.count, order, instances: read.instances })
}
