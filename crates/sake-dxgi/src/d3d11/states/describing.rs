//! 状態の物の説明を返す。
use super::*;

/// 状態の説明の語を `out` へ書く。
///
/// # 契約
/// - 拒む: 種類の合う状態でないか、書けない出力先なら `End`
/// - 後: 直した説明から `pick` の選んだ語を書く @test(sake::guests d3d11make::the_default_host_matches_windows)
#[flux_rs::spec(fn<F>(&mut Ctx<Dxgi>, &str, Class, (ComObject, Va), F) -> Result<Reply, End>)]
pub(super) fn describe<F: Fn(usize) -> bool>(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, class: Class, (this, out): (ComObject, Va), pick: F) -> Result<Reply, End> {
    let id = ctx.dll().id(api, this.0)?;
    let state = ctx.dll().state_of(id, class).ok_or(unsupported(api, D3d11Case::NotState))?;
    let mut bytes = Vec::new();
    for (at, word) in state.desc.iter().enumerate() {
        if pick(at) {
            bytes.extend(word.to_le_bytes());
        }
    }
    put(ctx, api, out.get(), &bytes)?;
    Ok(Reply::Return(S_OK))
}

/// 混ぜ方の状態の、版 1 の 82 語の説明。
pub(super) fn blend_words(ctx: &Ctx<'_, '_, Dxgi>, api: &'static str, this: ComObject) -> Result<Vec<u32>, End> {
    let id = ctx.dll().id(api, this.0)?;
    Ok(ctx.dll().state_of(id, Class::Blend).ok_or(unsupported(api, D3d11Case::NotState))?.desc.clone())
}

/// 混ぜ方の説明の語を `out` へ書く。
pub(super) fn put_blend(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, out: Va, words: &[u32]) -> Result<Reply, End> {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    put(ctx, api, out.get(), &bytes)?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11BlendState::GetDesc。
///
/// # 契約
/// - 拒む: 混ぜ方の状態でないか、書けない出力先なら `End`
/// - 後: 直した説明を版 0 の並びで書く @test(sake::guests d3d11make::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn blend_desc(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va)) -> Result<Reply, End> {
    let words = described101(&blend_words(ctx, "ID3D11BlendState::GetDesc", args.0)?);
    put_blend(ctx, "ID3D11BlendState::GetDesc", args.1, &words)
}

/// ID3D10BlendState1::GetDesc (ID3D10BlendState と共通)。
///
/// # 契約
/// - 拒む: 混ぜ方の状態でないか、書けない出力先なら `End`
/// - 後: [`described10`] の語を書く @test(sake::guests d3d10state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn blend_desc10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D10BlendState::GetDesc";
    let words = described10(&blend_words(ctx, API, this)?);
    put_blend(ctx, API, out, &words)
}

/// ID3D10BlendState1::GetDesc1。
///
/// # 契約
/// - 拒む: 混ぜ方の状態でないか、書けない出力先なら `End`
/// - 後: [`described101`] の語を書く @test(sake::guests d3d10state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn blend_desc101(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D10BlendState1::GetDesc1";
    let words = described101(&blend_words(ctx, API, this)?);
    put_blend(ctx, API, out, &words)
}

/// ID3D11BlendState1::GetDesc1。
///
/// # 契約
/// - 拒む: 混ぜ方の状態でないか、書けない出力先なら `End`
/// - 後: 直した説明を書く @test(sake::guests d3d11state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn blend_desc1(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va)) -> Result<Reply, End> {
    describe(ctx, "ID3D11BlendState1::GetDesc1", Class::Blend, args, |_| true)
}

/// ID3D11DepthStencilState::GetDesc。
///
/// # 契約
/// - 拒む: 深さとステンシルの状態でないか、書けない出力先なら `End`
/// - 後: 直した説明を書く @test(sake::guests d3d11make::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn depth_desc(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va)) -> Result<Reply, End> {
    describe(ctx, "ID3D11DepthStencilState::GetDesc", Class::Depth, args, |_| true)
}

/// ID3D11RasterizerState::GetDesc。
///
/// # 契約
/// - 拒む: 塗り方の状態でないか、書けない出力先なら `End`
/// - 後: 直した説明の、版 0 の 10 語を書く @test(sake::guests d3d11make::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn raster_desc(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va)) -> Result<Reply, End> {
    describe(ctx, "ID3D11RasterizerState::GetDesc", Class::Raster, args, |at| at < 10)
}

/// ID3D11RasterizerState1::GetDesc1。
///
/// # 契約
/// - 拒む: 塗り方の状態でないか、書けない出力先なら `End`
/// - 後: 直した説明を書く @test(sake::guests d3d11state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn raster_desc1(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va)) -> Result<Reply, End> {
    describe(ctx, "ID3D11RasterizerState1::GetDesc1", Class::Raster, args, |at| at < 11)
}

/// ID3D11RasterizerState2::GetDesc2。
///
/// # 契約
/// - 拒む: 塗り方の状態でないか、書けない出力先なら `End`
/// - 後: 直した説明と保守的な塗り方の 12 語を書く @test(sake::guests d3d11later::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn raster_desc2(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11RasterizerState2::GetDesc2";
    let id = ctx.dll().id(API, this.0)?;
    let state = ctx.dll().state_of(id, Class::Raster).ok_or(unsupported(API, D3d11Case::NotState))?;
    let mut words = [0_u32; 12];
    for (word, held) in words.iter_mut().zip(&state.desc) {
        *word = *held;
    }
    put_words(ctx, API, out, words)?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11SamplerState::GetDesc。
///
/// # 契約
/// - 拒む: 標本の取り方の状態でないか、書けない出力先なら `End`
/// - 後: 直した説明を書く @test(sake::guests d3d11make::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn sampler_desc(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va)) -> Result<Reply, End> {
    describe(ctx, "ID3D11SamplerState::GetDesc", Class::Sampler, args, |_| true)
}
