//! 入力・出力・ラスタライザ・述語の取り出しと設定。
use super::*;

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
