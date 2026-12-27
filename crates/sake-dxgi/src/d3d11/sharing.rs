//! 共有の資源: IDXGIResource::GetSharedHandle と ID3D11Device::OpenSharedResource。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Handle};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, S_OK};
use sake_d3d11_core::faces::Shape;
use sake_d3d11_core::lives::Id;
use sake_d3d11_core::resource::{MISC_SHARED_NT, MISC_SHARING, MISC_STRUCTURED, Shape as Dimensions};
use sake_save::Save;

use super::Kind as Child;
use super::vtables;
use crate::d3d11::cases::D3d11Case;
use crate::dxgi::object::{Kind, hand_out, place, put, read_iid};
use crate::dxgi::{Dxgi, E_INVALIDARG, E_NOINTERFACE, S_FALSE};

/// 手放された資源のハンドルを開いた答え (guest/d3d11handle.golden の all.gone)。
const GONE: u32 = 0x8876_0873;

/// 開いた共有の資源。中身は元の資源のもの。
#[derive(Clone, Copy, Debug, Save)]
pub(crate) struct Opened {
    /// 中身を持つ資源。
    #[save(1)]
    root: Id,
    /// 次元。
    #[save(2)]
    dimensions: Dimensions,
    /// 番が一つか。
    #[save(3)]
    single: bool,
    /// 構造の並びのバッファか。
    #[save(4)]
    structured: bool,
}

impl Opened {
    /// 中身を持つ資源の番号。
    pub(crate) const fn root(self) -> Id {
        self.root
    }

    /// QueryInterface の答えを決める形。
    ///
    /// # 契約
    /// - 後: 元の資源と同じ形 @test(sake::guests d3d11handle::the_default_host_matches_windows)
    pub(crate) const fn shape(self) -> Shape {
        match self.dimensions {
            Dimensions::Buffer => Shape::Buffer { structured: self.structured },
            Dimensions::Line if self.single => Shape::Line,
            Dimensions::Line => Shape::Lines,
            Dimensions::Plane if self.single => Shape::Plane,
            Dimensions::Plane => Shape::Planes,
            Dimensions::Volume => Shape::Volume,
        }
    }

    /// 主な面の仮想関数の表。
    ///
    /// # 契約
    /// - 後: 次元の表 @test(sake::guests d3d11handle::the_default_host_matches_windows)
    pub(crate) const fn interface(self) -> &'static Interface {
        match self.dimensions {
            Dimensions::Buffer => &vtables::ID3D11BUFFER,
            Dimensions::Line => &vtables::ID3D11TEXTURE1D,
            Dimensions::Plane => &vtables::ID3D11TEXTURE2D1,
            Dimensions::Volume => &vtables::ID3D11TEXTURE3D1,
        }
    }
}

/// IDXGIResource::GetSharedHandle。
///
/// # 契約
/// - 拒む: 資源でないか、測っていない共有の旗か、書けない出力先なら `End`
/// - 後: 共有の旗の無い資源は NULL を書いて S_OK。他は資源ごとに一つのハンドル (開いた資源は元の資源のもの) @test(sake::guests d3d11handle::the_default_host_matches_windows) @test(sake::guests d3d11keyed::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(crate) fn get_shared_handle(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIResource1::GetSharedHandle";
    let (id, resource) = ctx.dll().resource(API, this.0)?;
    let misc = resource.misc;
    if misc & MISC_SHARED_NT != 0 {
        return Err(unsupported(API, D3d11Case::SharedKind));
    }
    let handle = if misc & MISC_SHARING == 0 {
        0
    } else {
        let root = ctx.dll().root(id)?;
        ctx.dll_mut().shared.give(root).ok_or(sake::win::state("共有のハンドルが尽きた"))?
    };
    put(ctx, API, out.get(), &handle.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11Device::OpenSharedResource。
///
/// # 契約
/// - 拒む: 装置でないか、測っていない IID か、書けない出力先なら `End`
/// - 後: 渡したことのないハンドルは E_INVALIDARG、手放された資源のハンドルは 0x88760873 で、出力先があれば NULL を書く。出力先が NULL なら S_FALSE。答えない IID は E_NOINTERFACE で NULL。他は中身を分け合う新しい資源 @test(sake::guests d3d11handle::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Handle, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn open_shared_resource(ctx: &mut Ctx<'_, '_, Dxgi>, (this, shared, iid, out): (ComObject, Handle, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device3::OpenSharedResource";
    let device = ctx.dll().device(API, this.0)?.0;
    let fail = |ctx: &mut Ctx<'_, '_, Dxgi>, answer: u32| {
        if out.get() != 0 {
            put(ctx, API, out.get(), &0_u32.to_le_bytes())?;
        }
        Ok(Reply::Return(answer))
    };
    let Some(root) = ctx.dll().shared.find(shared.0) else {
        return fail(ctx, E_INVALIDARG);
    };
    if ctx.dll().object(root).is_err() {
        return fail(ctx, GONE);
    }
    if out.get() == 0 {
        return Ok(Reply::Return(S_FALSE));
    }
    let resource = ctx.dll().resource_of(root)?;
    let opened = Opened { root, dimensions: resource.shape, single: resource.subs() == 1, structured: resource.misc & MISC_STRUCTURED != 0 };
    let name = read_iid(ctx, API, iid.get())?;
    if name.and_then(|name| opened.shape().answer(name)).is_none() {
        return fail(ctx, E_NOINTERFACE);
    }
    let id = place(ctx.dll_mut(), Kind::Child(Child::Opened(opened)), vec![device], vec![root])?;
    hand_out(ctx, API, id, (iid, out))
}
