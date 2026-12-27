//! 状態の物を作る。
use super::*;

/// 直した説明の状態を `out` へ書く。
///
/// # 契約
/// - 拒む: 装置でない、測っていない組、書けない出力先なら `End`
/// - 後: 同じ装置の等しい状態があればその参照を一つ増やし、無ければ参照 1 で作って面 `shown` の番地を書き S_OK。誤った説明は E_INVALIDARG で NULL。出力先が NULL で受ける説明なら作らず S_FALSE @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32, Class, Result<Vec<u32>, Refused>, (u32, Face)) -> Result<Reply, End>)]
pub(super) fn create(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, this: u32, class: Class, checked: Result<Vec<u32>, Refused>, (out, shown): (u32, Face)) -> Result<Reply, End> {
    let device = ctx.dll().device(api, this)?.0;
    let desc = match checked {
        Ok(desc) => desc,
        // ID3D10Device の CreateBlendState と CreateBlendState1 は、拒んだ出力先に書かない。
        Err(refused) => return failed(ctx, api, if shown == Face::D3d10Blend { 0 } else { out }, refused),
    };
    if out == 0 {
        return Ok(Reply::Return(S_FALSE));
    }
    let state = State { class, device, desc };
    let id = match ctx.dll().state_like(&state) {
        Some(id) => id,
        None => place(ctx.dll_mut(), Kind::Child(Child::State(state)), vec![device], Vec::new())?,
    };
    ctx.dll_mut().retain(id)?;
    let made = face(ctx, id, shown)?;
    put(ctx, api, out, &made.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// 混ぜ方 (版 0 の 66 語)の説明を読んで直し、面 `shown` で返す。
///
/// # 契約
/// - 拒む: [`create`] の拒むものと、読めない説明
/// - 後: [`create`] と同じ @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake::guests d3d10state::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, (ComObject, Va, Va), Face) -> Result<Reply, End>)]
pub(super) fn blended_state(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (this, desc, out): (ComObject, Va, Va), shown: Face) -> Result<Reply, End> {
    let checked = words::<66>(ctx, api, desc.get())?.ok_or(Refused::Bad).and_then(|desc| blend(&desc));
    create(ctx, api, this.0, Class::Blend, checked, (out.get(), shown))
}

/// 深さとステンシルの説明を読んで直し、面 `shown` で返す。
///
/// # 契約
/// - 拒む: [`create`] の拒むものと、読めない説明
/// - 後: [`create`] と同じ @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake::guests d3d10state::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, (ComObject, Va, Va), Face) -> Result<Reply, End>)]
pub(super) fn depth_state(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (this, desc, out): (ComObject, Va, Va), shown: Face) -> Result<Reply, End> {
    let checked = words(ctx, api, desc.get())?.ok_or(Refused::Bad).and_then(depth);
    create(ctx, api, this.0, Class::Depth, checked, (out.get(), shown))
}

/// 塗り方 (版 0 の 10 語)の説明を読んで直し、面 `shown` で返す。
///
/// # 契約
/// - 拒む: [`create`] の拒むものと、読めない説明
/// - 後: [`create`] と同じ @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake::guests d3d10state::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, (ComObject, Va, Va), Face) -> Result<Reply, End>)]
pub(super) fn raster_state(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (this, desc, out): (ComObject, Va, Va), shown: Face) -> Result<Reply, End> {
    let checked = words::<10>(ctx, api, desc.get())?.ok_or(Refused::Bad).and_then(|[a, b, c, d, e, f, g, h, i, j]| raster([a, b, c, d, e, f, g, h, i, j, 0]));
    create(ctx, api, this.0, Class::Raster, checked, (out.get(), shown))
}

/// 標本の取り方の説明を読んで直し、面 `shown` で返す。
///
/// # 契約
/// - 拒む: [`create`] の拒むものと、読めない説明
/// - 後: [`create`] と同じ @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake::guests d3d10state::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, (ComObject, Va, Va), Face) -> Result<Reply, End>)]
pub(super) fn sampler_state(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (this, desc, out): (ComObject, Va, Va), shown: Face) -> Result<Reply, End> {
    let checked = words(ctx, api, desc.get())?.ok_or(Refused::Bad).and_then(sampler);
    create(ctx, api, this.0, Class::Sampler, checked, (out.get(), shown))
}

/// ID3D11Device::CreateBlendState。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: 受ける説明なら混ぜ方の状態で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_blend_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    blended_state(ctx, "ID3D11Device::CreateBlendState", (this, desc, out), Face::Main)
}

/// ID3D11Device1::CreateBlendState1。
///
/// # 契約
/// - 拒む: 装置でない、論理の演算の説明、読み書きできない番地なら `End`
/// - 後: 受ける説明なら混ぜ方の状態で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11state::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_blend_state1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device1::CreateBlendState1";
    let checked = words::<82>(ctx, API, desc.get())?.ok_or(Refused::Bad).and_then(|desc| blend1(&desc));
    create(ctx, API, this.0, Class::Blend, checked, (out.get(), Face::Main))
}

/// ID3D11Device::CreateDepthStencilState。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: 受ける説明なら深さとステンシルの状態で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_depth_stencil_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    depth_state(ctx, "ID3D11Device::CreateDepthStencilState", (this, desc, out), Face::Main)
}

/// ID3D11Device::CreateRasterizerState。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: 受ける説明なら塗り方の状態で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_rasterizer_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    raster_state(ctx, "ID3D11Device::CreateRasterizerState", (this, desc, out), Face::Main)
}

/// ID3D11Device1::CreateRasterizerState1。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: 受ける説明なら塗り方の状態で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11state::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_rasterizer_state1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device1::CreateRasterizerState1";
    let checked = words(ctx, API, desc.get())?.ok_or(Refused::Bad).and_then(raster);
    create(ctx, API, this.0, Class::Raster, checked, (out.get(), Face::Main))
}

/// ID3D11Device3::CreateRasterizerState2。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: 受ける説明なら塗り方の状態で S_OK、誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE @test(sake::guests d3d11later::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_rasterizer_state2(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device3::CreateRasterizerState2";
    let checked = words(ctx, API, desc.get())?.ok_or(Refused::Bad).and_then(raster2);
    create(ctx, API, this.0, Class::Raster, checked, (out.get(), Face::Main))
}

/// ID3D11Device::CreateSamplerState。
///
/// # 契約
/// - 拒む: 装置でない、測っていない縁の色、読み書きできない番地なら `End`
/// - 後: 受ける説明なら標本の取り方の状態で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_sampler_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    sampler_state(ctx, "ID3D11Device::CreateSamplerState", (this, desc, out), Face::Main)
}

/// ID3D10Device1::CreateBlendState。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: 受ける説明なら混ぜ方の状態の D3D10 の面で S_OK、誤った説明は E_INVALIDARG @test(sake::guests d3d10state::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_blend_state10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D10Device1::CreateBlendState";
    let checked = words::<17>(ctx, API, desc.get())?.ok_or(Refused::Bad).and_then(|desc| blend10(&desc));
    create(ctx, API, this.0, Class::Blend, checked, (out.get(), Face::D3d10Blend))
}

/// ID3D10Device1::CreateBlendState1。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: 受ける説明なら混ぜ方の状態の D3D10 の面で S_OK、誤った説明は E_INVALIDARG @test(sake::guests d3d10state::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_blend_state101(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    blended_state(ctx, "ID3D10Device1::CreateBlendState1", (this, desc, out), Face::D3d10Blend)
}

/// ID3D10Device1::CreateDepthStencilState。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: 受ける説明なら深さとステンシルの状態の D3D10 の面で S_OK、誤った説明は E_INVALIDARG @test(sake::guests d3d10state::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_depth_stencil_state10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    depth_state(ctx, "ID3D10Device1::CreateDepthStencilState", (this, desc, out), Face::D3d10Depth)
}

/// ID3D10Device1::CreateRasterizerState。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: 受ける説明なら塗り方の状態の D3D10 の面で S_OK、誤った説明は E_INVALIDARG @test(sake::guests d3d10state::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_rasterizer_state10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    raster_state(ctx, "ID3D10Device1::CreateRasterizerState", (this, desc, out), Face::D3d10Raster)
}

/// ID3D10Device1::CreateSamplerState。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: 受ける説明なら標本の取り方の状態の D3D10 の面で S_OK、誤った説明は E_INVALIDARG @test(sake::guests d3d10state::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_sampler_state10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    sampler_state(ctx, "ID3D10Device1::CreateSamplerState", (this, desc, out), Face::D3d10Sampler)
}
