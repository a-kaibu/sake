//! Direct3D 10 の見え方。
use super::*;

/// D3D10 の装置の見え方を作る。
///
/// # 契約
/// - 拒む: 装置と資源でない、測っていない段・組、読み書きできない番地なら `End`
/// - 後: 受ける説明なら D3D10 の面の参照 1 の見え方で S_OK、NULL の資源と誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d10view::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
pub(super) fn viewed(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, role: Role, (this, resource, desc, out): (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    let device = ctx.dll().device(api, this.0)?.0;
    if resource.0 == 0 {
        return failed(ctx, api, out.get(), Refused::Bad);
    }
    let profile = profile(ctx, api, this.0)?;
    // シェーダの見え方の説明は 6 語、他は 5 語。
    let words = match role {
        Role::Shader => words::<6>(ctx, api, desc.get())?,
        Role::Target | Role::Depth | Role::Unordered => words::<5>(ctx, api, desc.get())?.map(|[a, b, c, d, e]| [a, b, c, d, e, 0]),
    };
    let asked = match words.map(|words| ten_desc(role, words, profile)).transpose() {
        Ok(asked) => asked,
        Err(refused) => return failed(ctx, api, out.get(), refused),
    };
    build(ctx, api, device, (role, resource, asked, 0, out, true))
}

/// ID3D10Device1::CreateShaderResourceView。
///
/// # 契約
/// - 拒む: [`viewed`] の拒むもの
/// - 後: [`viewed`] の答え @test(sake::guests d3d10view::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_shader_resource_view10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    viewed(ctx, "ID3D10Device1::CreateShaderResourceView", Role::Shader, args)
}

/// ID3D10Device1::CreateShaderResourceView1。
///
/// # 契約
/// - 拒む: [`viewed`] の拒むもの
/// - 後: [`viewed`] の答え @test(sake::guests d3d10view::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_shader_resource_view101(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    viewed(ctx, "ID3D10Device1::CreateShaderResourceView1", Role::Shader, args)
}

/// ID3D10Device1::CreateRenderTargetView。
///
/// # 契約
/// - 拒む: [`viewed`] の拒むもの
/// - 後: [`viewed`] の答え @test(sake::guests d3d10view::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_render_target_view10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    viewed(ctx, "ID3D10Device1::CreateRenderTargetView", Role::Target, args)
}

/// ID3D10Device1::CreateDepthStencilView。
///
/// # 契約
/// - 拒む: [`viewed`] の拒むもの
/// - 後: [`viewed`] の答え @test(sake::guests d3d10view::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_depth_stencil_view10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    viewed(ctx, "ID3D10Device1::CreateDepthStencilView", Role::Depth, args)
}

/// D3D10 の見え方の GetResource。
///
/// # 契約
/// - 拒む: 見え方でないか、書けない出力先なら `End`
/// - 後: 見る資源の D3D10 の面を書き、参照を一つ増やす @test(sake::guests d3d10view::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn view_resource10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D10View::GetResource";
    let id = ctx.dll().id(API, this.0)?;
    let resource = ctx.dll().view_of(id).ok_or(unsupported(API, D3d11Case::NotView))?.resource;
    let seen = ctx.dll().shape(resource)?.answer(Iid::Resource10).ok_or(state("D3D10 の面の無い資源の見え方"))?;
    ctx.dll_mut().retain(resource)?;
    let addr = face(ctx, resource, seen)?;
    put(ctx, API, out.get(), &addr.to_le_bytes())?;
    Ok(Reply::Return(0))
}

/// D3D10 の見え方の GetDesc と GetDesc1。
///
/// # 契約
/// - 拒む: 見え方でないか、書けない出力先なら `End`
/// - 後: 次元の使う語だけを書く。深さの説明に旗は無い @test(sake::guests d3d10view::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn view_desc10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D10View::GetDesc";
    let id = ctx.dll().id(API, this.0)?;
    let words = ctx.dll().view_of(id).ok_or(unsupported(API, D3d11Case::NotView))?.described_ten().ok_or(state("見え方の次元"))?;
    put_words(ctx, API, out, words)?;
    Ok(Reply::Return(0))
}
