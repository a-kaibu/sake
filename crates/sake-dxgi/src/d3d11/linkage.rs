//! ID3D11ClassLinkage と ID3D11ClassInstance。

use sake_d3d11_core::faces::Face;
use sake_d3d11_core::linkage::Instance;
use sake_d3d11_core::lives::Id;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use super::Kind as Child;
use crate::d3d11::cases::D3d11Case;
use crate::dxgi::object::{Kind, face, put};
use crate::dxgi::Dxgi;

impl Dxgi {
    /// 装置 `device` のクラスの結び付き `this` の番号。
    ///
    /// # 契約
    /// - 拒む: この装置の結び付きでなければ `End`
    /// - 後: 番号 @test(sake::guests d3d11linkage::the_default_host_matches_windows)
    pub(super) fn linkage(&self, api: &'static str, this: u32, device: Id) -> Result<Id, End> {
        let id = self.id(api, this)?;
        let ours = matches!(self.object(id)?.kind, Kind::Child(Child::Linkage(_))) && self.device_of(id)? == device;
        if ours { Ok(id) } else { Err(unsupported(api, D3d11Case::ClassLinkage)) }
    }

    /// インスタンス `this` と、作った結び付き。
    fn instance(&self, api: &'static str, this: u32) -> Result<(Id, &Instance), End> {
        let id = self.id(api, this)?;
        let Kind::Child(Child::Instance(linkage, instance)) = &self.object(id)?.kind else {
            return Err(unsupported(api, D3d11Case::ClassLinkage));
        };
        Ok((*linkage, instance))
    }
}

/// ID3D11ClassInstance::GetClassLinkage。
///
/// # 契約
/// - 拒む: インスタンスでないか、書けない出力先なら `End`
/// - 後: 参照を一つ足した結び付き @test(sake::guests d3d11linkage::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を足した後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn instance_linkage(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11ClassInstance::GetClassLinkage";
    let (linkage, _) = ctx.dll().instance(API, this.0)?;
    ctx.dll_mut().retain(linkage)?;
    let address = face(ctx, linkage, Face::Main)?;
    put(ctx, API, out.get(), &address.to_le_bytes())?;
    Ok(Reply::Return(0))
}
