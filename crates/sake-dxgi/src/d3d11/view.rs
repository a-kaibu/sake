//! 資源の見え方 (ID3D11ShaderResourceView・RenderTargetView・DepthStencilView・UnorderedAccessView) を作り、説明を尋ねる方法。確かめ方は [`sake_d3d11_core::view`]。

use sake::guest::Va;
use sake::win::args::ComObject;
use super::Kind as Child;
use super::create::{failed, words};
use sake_d3d11_core::describe::Refused;
use sake_d3d11_core::view::{self, Role, check};
use sake::end::End;
use sake::win::{Reply, state};
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::object::{Kind, face, make, put, put_words};
use sake_d3d11_core::faces::{Face, Iid};
use sake_d3d11_core::lives::Id;
use crate::dxgi::{Dxgi, S_FALSE};
use sake::win::ole32::com::S_OK;

/// 番号で資源を指す見え方。
pub(crate) type View = view::View<Id>;

impl Dxgi {
    /// 番号 `id` の見え方。
    pub(super) fn view_of(&self, id: Id) -> Option<&View> {
        let Kind::Child(Child::View(view)) = &self.object(id).ok()?.kind else {
            return None;
        };
        Some(view)
    }

    /// [`Dxgi::view_of`] の書き換えられる形。
    pub(super) fn view_mut(&mut self, id: Id) -> Result<&mut View, End> {
        let Kind::Child(Child::View(view)) = &mut self.object_mut(id)?.kind else {
            return Err(sake::win::state("見え方でないオブジェクト"));
        };
        Ok(view)
    }

    /// 面 `this` の、種類 `role` の見え方の番号。
    pub(super) fn view(&self, api: &'static str, this: u32, role: Role) -> Result<(Id, &View), End> {
        let id = self.id(api, this)?;
        self.view_of(id).filter(|view| view.role == role).map(|view| (id, view)).ok_or(unsupported(api, D3d11Case::NotView))
    }

    /// 面 `this` の、どの種類でもよい見え方。
    pub(super) fn any_view(&self, api: &'static str, this: u32) -> Result<&View, End> {
        self.view_of(self.id(api, this)?).ok_or(unsupported(api, D3d11Case::NotView))
    }
}

/// 見え方を作る。
///
/// # 契約
/// - 拒む: 装置と資源でない、測っていない組、読み書きできない番地なら `End`
/// - 後: 受ける説明なら、装置の見せる参照と資源の内の参照を一つずつ持つ参照 1 の見え方で S_OK。NULL の資源と誤った説明は E_INVALIDARG で NULL。出力先が NULL で受ける説明なら作らず S_FALSE @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Role, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, role: Role, (this, resource, desc, out): (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    let device = ctx.dll().device(api, this.0)?.0;
    if resource.0 == 0 {
        return failed(ctx, api, out.get(), Refused::Bad);
    }
    let asked = match role {
        Role::Shader | Role::Depth => words::<6>(ctx, api, desc.get())?,
        Role::Target | Role::Unordered => words::<5>(ctx, api, desc.get())?.map(|[a, b, c, d, e]| [a, b, c, d, e, 0]),
    };
    build(ctx, api, device, (role, resource, asked, 0, out, false))
}

/// 版1の見え方 (CreateShaderResourceView1・CreateRenderTargetView1・CreateUnorderedAccessView1) を作る。
///
/// # 契約
/// - 拒む: [`create`] と同じ
/// - 後: 版0の語の確かめに加え、0 でない面の番号は E_INVALIDARG で NULL (受ける形はどれも面が一つ) @test(sake::guests d3d11planes::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Role, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
fn create_later(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, role: Role, (this, resource, desc, out): (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    let device = ctx.dll().device(api, this.0)?.0;
    if resource.0 == 0 {
        return failed(ctx, api, out.get(), Refused::Bad);
    }
    let words = if matches!(role, Role::Target | Role::Unordered) {
        words::<6>(ctx, api, desc.get())?.map(|[a, b, c, d, e, f]| [a, b, c, d, e, f, 0])
    } else {
        words::<7>(ctx, api, desc.get())?
    };
    let (asked, plane) = match words.map(|words| view::split(role, words)) {
        Some((asked, plane)) => (Some(asked), plane),
        None => (None, 0),
    };
    build(ctx, api, device, (role, resource, asked, plane, out, false))
}

/// 版0の語 `asked` と面の番号 `plane` を確かめて、装置 `device` の見え方を作る。
///
/// # 契約
/// - 拒む: 資源でない、測っていない組、書けない出力先なら `End`
/// - 後: [`create`] の答え
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
pub(super) fn build(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, device: Id, (role, resource, asked, plane, out, ten): (Role, ComObject, Option<[u32; 6]>, u32, Va, bool)) -> Result<Reply, End> {
    let (id, found) = ctx.dll().resource(api, resource.0)?;
    let view = match check(role, id, found, asked).and_then(|view| if plane == 0 { Ok(view) } else { Err(Refused::Bad) }) {
        Ok(view) => view,
        Err(refused) => return failed(ctx, api, out.get(), refused),
    };
    if out.get() == 0 {
        return Ok(Reply::Return(S_FALSE));
    }
    let mut made = make(ctx, Kind::Child(Child::View(view)), vec![device], vec![id])?;
    if ten {
        let id = ctx.dll().id(api, made)?;
        let shape = ctx.dll().shape(id)?;
        let seen = match role {
            Role::Shader => shape.answer(Iid::ShaderResourceView10),
            Role::Target => shape.answer(Iid::RenderTargetView10),
            Role::Depth => shape.answer(Iid::DepthStencilView10),
            Role::Unordered => None,
        };
        made = face(ctx, id, seen.ok_or(state("D3D10 の装置の見え方に D3D10 の面が無い"))?)?;
    }
    put(ctx, api, out.get(), &made.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11Device::CreateShaderResourceView。
///
/// # 契約
/// - 拒む: 装置と資源でない、測っていない組、読み書きできない番地なら `End`
/// - 後: 受ける説明なら参照 1 の見え方で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_shader_resource_view(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D11Device::CreateShaderResourceView", Role::Shader, args)
}

/// ID3D11Device::CreateRenderTargetView。
///
/// # 契約
/// - 拒む: 装置と資源でない、測っていない組、読み書きできない番地なら `End`
/// - 後: 受ける説明なら参照 1 の見え方で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_render_target_view(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D11Device::CreateRenderTargetView", Role::Target, args)
}

/// ID3D11Device::CreateDepthStencilView。
///
/// # 契約
/// - 拒む: 装置と資源でない、測っていない組、読み書きできない番地なら `End`
/// - 後: 受ける説明なら参照 1 の見え方で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_depth_stencil_view(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D11Device::CreateDepthStencilView", Role::Depth, args)
}

/// ID3D11Device::CreateUnorderedAccessView。
///
/// # 契約
/// - 拒む: 装置と資源でない、測っていない組、読み書きできない番地なら `End`
/// - 後: 受ける説明なら参照 1 の見え方で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_unordered_access_view(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D11Device::CreateUnorderedAccessView", Role::Unordered, args)
}

/// ID3D11Device3::CreateShaderResourceView1。
///
/// # 契約
/// - 拒む: 装置と資源でない、測っていない組、読み書きできない番地なら `End`
/// - 後: 受ける説明なら参照 1 の見え方で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11planes::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_shader_resource_view1(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    create_later(ctx, "ID3D11Device3::CreateShaderResourceView1", Role::Shader, args)
}

/// ID3D11Device3::CreateRenderTargetView1。
///
/// # 契約
/// - 拒む: 装置と資源でない、測っていない組、読み書きできない番地なら `End`
/// - 後: 受ける説明なら参照 1 の見え方で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11planes::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_render_target_view1(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    create_later(ctx, "ID3D11Device3::CreateRenderTargetView1", Role::Target, args)
}

/// ID3D11Device3::CreateUnorderedAccessView1。
///
/// # 契約
/// - 拒む: 装置と資源でない、測っていない組、読み書きできない番地なら `End`
/// - 後: 受ける説明なら参照 1 の見え方で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11uav1::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_unordered_access_view1(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    create_later(ctx, "ID3D11Device3::CreateUnorderedAccessView1", Role::Unordered, args)
}

/// ID3D11View::GetResource。
///
/// # 契約
/// - 拒む: 見え方でないか、書けない出力先なら `End`
/// - 後: 見る資源の主な面を書き、参照を一つ増やす @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_resource(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11View::GetResource";
    let id = ctx.dll().id(API, this.0)?;
    let resource = ctx.dll().view_of(id).ok_or(unsupported(API, D3d11Case::NotView))?.resource;
    ctx.dll_mut().retain(resource)?;
    let addr = face(ctx, resource, Face::Main)?;
    put(ctx, API, out.get(), &addr.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// 見え方の GetDesc。
///
/// # 契約
/// - 拒む: 見え方でないか、書けない出力先なら `End`
/// - 後: 形・次元・番の範囲の、次元の使う語だけを書く @test(sake::guests d3d11make::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn view_desc(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11View::GetDesc";
    let id = ctx.dll().id(API, this.0)?;
    let words = ctx.dll().view_of(id).ok_or(unsupported(API, D3d11Case::NotView))?.described().ok_or(state("見え方の次元"))?;
    put_words(ctx, API, out, words)?;
    Ok(Reply::Return(S_OK))
}

/// 版1の見え方の GetDesc1。
///
/// # 契約
/// - 拒む: 見え方でないか、書けない出力先なら `End`
/// - 後: [`view_desc`] の語に、2D の次元は面の番号を足して書く @test(sake::guests d3d11planes::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn view_desc1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11View::GetDesc1";
    let id = ctx.dll().id(API, this.0)?;
    let words = ctx.dll().view_of(id).ok_or(unsupported(API, D3d11Case::NotView))?.described_later().ok_or(state("見え方の次元"))?;
    put_words(ctx, API, out, words)?;
    Ok(Reply::Return(S_OK))
}
