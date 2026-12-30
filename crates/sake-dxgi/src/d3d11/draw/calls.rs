//! Draw の呼び出し。
use super::*;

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
