//! 資源 (ID3D11Resource・ID3D10Resource・IDXGIResource) を尋ね、追い出しの順を決める方法。
//!
//! 開いた共有の資源は、元の資源の中身を答える。
//!
//! 実機 (guest/d3d11make.golden・d3d11use.golden・d3d10res.golden・d3d11handle.golden)。

use sake_core::end::Broken;
use sake_winapi::args::{ComObject, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::lookup::object_of;

use super::Kind;
use super::child::Child;
use super::describing::Described;
use super::parts::Resource;
use crate::cases::D3d11CoreCase;
use crate::lives::{Id, Objects};
use crate::resource::{Shape, purpose};
use crate::ten;

#[cfg(test)]
mod tests;

/// S_OK。
const S_OK: u32 = 0;

/// 面 `this` の資源の番号と、中身を持つ資源の番号 (開いた共有の資源なら元の資源)。
pub(super) fn found(objects: &Objects<Kind>, this: ComObject) -> Result<(Id, Id), Halt> {
    let id = objects.id(this.0).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    let object = objects.get(id).ok_or(Halt::Broken(Broken::State("番号のオブジェクトが無い")))?;
    Ok((id, root_of(&object.kind, id)))
}

/// 中身を持つ資源の番号。開いた共有の資源は元の資源。
pub(super) const fn root_of(kind: &Kind, id: Id) -> Id {
    match kind {
        Kind::Child(Child::Opened(opened)) => opened.root(),
        Kind::Child(_) | Kind::Factory { .. } | Kind::Adapter { .. } | Kind::Output | Kind::Device(_) | Kind::SwapChain(_) => id,
    }
}

impl<'a> Described<'a> {
    /// 面 `this` の資源の番号と状態。
    fn resource(&self, this: ComObject) -> Result<(Id, &'a Resource), Halt> {
        let (id, root) = found(self.objects, this)?;
        let Some(Kind::Child(Child::Resource(resource))) = self.objects.get(root).map(|object| &object.kind) else {
            return Err(Halt::Refused(D3d11CoreCase::NotResource.into()));
        };
        Ok((id, resource))
    }
}

/// ID3D11Resource::GetType。
///
/// # 契約
/// - 拒む: 資源でないか、書けない出力先
/// - 後: D3D11_RESOURCE_DIMENSION を書く @test(sake::guests d3d11make::the_default_host_matches_windows)
pub fn resource_type(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let dimension = match view.resource(this)?.1.shape {
        Shape::Buffer => 1,
        Shape::Line => 2,
        Shape::Plane => 3,
        Shape::Volume => 4,
    };
    view.put(out, &[dimension], 1)
}

/// ID3D11Resource の GetDesc (バッファとテクスチャ)。
///
/// # 契約
/// - 拒む: 資源でないか、書けない出力先
/// - 後: 作ったときの説明の語を書く @test(sake::guests d3d11make::the_default_host_matches_windows)
pub fn resource_desc(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let (_, resource) = view.resource(this)?;
    view.put(out, &resource.desc, resource.desc.len())
}

/// ID3D11Texture2D1 と ID3D11Texture3D1 の GetDesc1。
///
/// # 契約
/// - 拒む: 資源でないか、書けない出力先
/// - 後: 説明の語の後ろに並び方を書く @test(sake::guests d3d11later::the_default_host_matches_windows)
pub fn resource_desc1(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let (_, resource) = view.resource(this)?;
    let mut words = resource.desc.clone();
    words.push(resource.layout);
    view.put(out, &words, words.len())
}

/// ID3D10Resource の GetDesc。
///
/// # 契約
/// - 拒む: 資源でないか、書けない出力先
/// - 後: D3D10 の説明の語を書く @test(sake::guests d3d10res::the_default_host_matches_windows)
pub fn resource_desc10(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let words = ten::described(view.resource(this)?.1);
    view.put(out, &words, words.len())
}

/// ID3D11Resource::GetEvictionPriority。
///
/// # 契約
/// - 拒む: 資源でない
/// - 後: 決めた順 @test(sake::guests d3d11use::the_default_host_matches_windows)
pub fn get_eviction_priority(view: Described<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(view.resource(this)?.1.priority))
}

/// IDXGIResource::GetEvictionPriority。
///
/// # 契約
/// - 拒む: 資源でないか、書けない出力先
/// - 後: 決めた順を書く @test(sake::guests d3d11use::the_default_host_matches_windows)
pub fn write_eviction_priority(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let priority = view.resource(this)?.1.priority;
    view.put(out, &[priority], 1)
}

/// IDXGIResource::GetUsage。
///
/// # 契約
/// - 拒む: 資源でないか、鎖の裏の面か、書けない出力先
/// - 後: 資源の使い道 (DXGI_USAGE) を書く @test(sake::guests d3d11use::the_default_host_matches_windows)
pub fn get_usage(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let (id, resource) = view.resource(this)?;
    let parent = view.objects.get(id).and_then(|object| object.parents().first().copied()).ok_or(Halt::Broken(Broken::State("DXGI のオブジェクトの持ち主が無い")))?;
    let parent = view.objects.get(parent).ok_or(Halt::Broken(Broken::State("DXGI のオブジェクトの持ち主が無い")))?;
    if matches!(parent.kind, Kind::SwapChain(_)) {
        return Err(Halt::Refused(D3d11CoreCase::BufferUsage.into()));
    }
    let usage = purpose(resource.usage, resource.bind);
    view.put(out, &[usage], 1)
}

/// ID3D11Resource::SetEvictionPriority。
///
/// # 契約
/// - 拒む: 資源でない
/// - 後: 中身を持つ資源の順を `priority` にする @test(sake::guests d3d11use::the_default_host_matches_windows)
pub fn set_eviction_priority(objects: &mut Objects<Kind>, (this, priority): (ComObject, Number)) -> Result<Answer, Halt> {
    let (_, root) = found(objects, this)?;
    let Some(Kind::Child(Child::Resource(resource))) = objects.get_mut(root).map(|object| &mut object.kind) else {
        return Err(Halt::Refused(D3d11CoreCase::NotResource.into()));
    };
    resource.priority = priority.0;
    Ok(Answer::new(S_OK))
}

/// 面 `this` の番号と、その中身を持つ資源の番号。
///
/// # 契約
/// - 拒む: 面でないか、資源でない
/// - 後: 面の物と、中身を持つ資源 @test(sake_d3d11_core::object::resources::tests::only_a_resource_has_backing) @test(sake::guests dxgisurface::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒む場合。
pub fn backed(objects: &Objects<Kind>, this: ComObject) -> Result<(Id, Id), Halt> {
    let (id, root) = found(objects, this)?;
    if !matches!(object_of(objects, root)?.kind, Kind::Child(Child::Resource(_))) {
        return Err(Halt::Refused(D3d11CoreCase::NotResource.into()));
    }
    Ok((id, root))
}
