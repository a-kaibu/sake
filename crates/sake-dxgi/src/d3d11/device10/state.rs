//! 入力・出力・ラスタライザ・述語の取り出しと設定。
use super::*;

/// ID3D10Device1::IAGetInputLayout。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 頂点の並びの D3D10 の面 (参照を一つ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ia_get_input_layout10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let reply = ia_get_input_layout(ctx, (this, out))?;
    reface(ctx, "ID3D10Device1::IAGetInputLayout", (out.get(), 1), Face::D3d10Layout)?;
    Ok(reply)
}

/// ID3D10Device1::IAGetVertexBuffers。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 口のバッファの D3D10 の面・歩幅・ずれ @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ia_get_vertex_buffers10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, out, strides, offsets): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    let reply = ia_get_vertex_buffers(ctx, (this, start, count, out, strides, offsets))?;
    reface(ctx, "ID3D10Device1::IAGetVertexBuffers", (out.get(), count.0), Face::D3d10Buffer)?;
    Ok(reply)
}

/// ID3D10Device1::IAGetIndexBuffer。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 番号のバッファの D3D10 の面・形式・ずれ @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ia_get_index_buffer10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out, format, offset): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    let reply = ia_get_index_buffer(ctx, (this, out, format, offset))?;
    reface(ctx, "ID3D10Device1::IAGetIndexBuffer", (out.get(), 1), Face::D3d10Buffer)?;
    Ok(reply)
}

/// ID3D10Device1::OMGetRenderTargets。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 描く先と深さの見え方の D3D10 の面 @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn om_get_render_targets10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, targets, depth): (ComObject, DataLength, Va, Va)) -> Result<Reply, End> {
    let reply = om_get_render_targets(ctx, (this, count, targets, depth))?;
    reface(ctx, "ID3D10Device1::OMGetRenderTargets", (targets.get(), count.0), Face::D3d10TargetView)?;
    reface(ctx, "ID3D10Device1::OMGetRenderTargets", (depth.get(), 1), Face::D3d10DepthView)?;
    Ok(reply)
}

/// ID3D10Device1::OMGetBlendState。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 混ぜ方の状態の D3D10 の面・係数・覆い @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn om_get_blend_state10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, blend, factor, mask): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    let reply = om_get_blend_state(ctx, (this, blend, factor, mask))?;
    reface(ctx, "ID3D10Device1::OMGetBlendState", (blend.get(), 1), Face::D3d10Blend)?;
    Ok(reply)
}

/// ID3D10Device1::OMGetDepthStencilState。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 深さの状態の D3D10 の面と基準の値 @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn om_get_depth_stencil_state10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, depth, reference): (ComObject, Va, Va)) -> Result<Reply, End> {
    let reply = om_get_depth_stencil_state(ctx, (this, depth, reference))?;
    reface(ctx, "ID3D10Device1::OMGetDepthStencilState", (depth.get(), 1), Face::D3d10Depth)?;
    Ok(reply)
}

/// ID3D10Device1::RSGetState。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 塗り方の状態の D3D10 の面か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn rs_get_state10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let reply = rs_get_state(ctx, (this, out))?;
    reface(ctx, "ID3D10Device1::RSGetState", (out.get(), 1), Face::D3d10Raster)?;
    Ok(reply)
}

/// ID3D10Device1::IASetVertexBuffers。
///
/// # 契約
/// - 拒む: 装置でない面、32 個の口の外、読めない番地なら `End`
/// - 後: 機能の段の口の数より後ろの口は捨て、残りを結び付ける @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ia_set_vertex_buffers10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, buffers, strides, offsets): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    let (_, device) = ctx.dll().device("ID3D10Device1::IASetVertexBuffers", this.0)?;
    let shown = Slots { start: start.0, count: count.0 }.clipped(device.vertex_slots());
    ia_set_vertex_buffers(ctx, (this, start, DataLength(shown), buffers, strides, offsets))
}

/// ID3D10Device1::SOGetTargets。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 口のバッファの D3D10 の面と、ずれ (結び付けた口は渡した値に依らず -1、空の口は 0) @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn so_get_targets10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, out, offsets): (ComObject, DataLength, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D10Device1::SOGetTargets";
    let reply = so_get_targets(ctx, (this, count, out))?;
    reface(ctx, API, (out.get(), count.0), Face::D3d10Buffer)?;
    if offsets.get() != 0 {
        let context = ctx.dll().context(API, this.0)?;
        let mut words = Vec::new();
        for at in 0..count.0 {
            let bound = ctx.dll().pipeline(context)?.at(Slot::Stream(at)).is_some();
            words.push(if bound { u32::MAX } else { 0 });
        }
        put_words(ctx, API, offsets, words)?;
    }
    Ok(reply)
}

/// ID3D10Device1::RSSetViewports。
///
/// # 契約
/// - 拒む: 文脈にできない面、16 より多い範囲、測っていない大きさ、読めない番地なら `End`
/// - 後: D3D10_VIEWPORT の整数を float にして、直ちの文脈の設定と同じ @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn rs_set_viewports10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, at): (ComObject, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D10Device1::RSSetViewports";
    let context = ctx.dll().context(API, this.0)?;
    let mut new = list(ctx, API, count.0, at.get())?;
    for words in &mut new {
        *words = from_ten(*words);
    }
    keep_viewports(ctx, API, context, new)
}

/// ID3D10Device1::RSGetViewports。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 今の範囲を D3D10_VIEWPORT で、直ちの文脈の取り出しと同じ数だけ @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn rs_get_viewports10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, many, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D10Device1::RSGetViewports";
    let context = ctx.dll().context(API, this.0)?;
    let mut known = ctx.dll().pipeline(context)?.viewports.clone();
    for words in &mut known {
        *words = to_ten(*words);
    }
    report(ctx, API, &known, (many, out))
}
