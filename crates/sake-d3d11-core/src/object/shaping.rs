//! オブジェクトが QueryInterface で答える形。

use sake_winapi::step::Halt;

use super::Kind;
use super::child::Child;
use super::lookup::{missing, object_of};
use super::resources::root_of;
use crate::faces::Shape;
use crate::lives::{Id, Objects};
use crate::resource::{MISC_KEYED, MISC_STRUCTURED};

/// 番号 `id` の中身を持つ資源のその他の旗。資源でなければ `None`。
fn misc(objects: &Objects<Kind>, id: Id) -> Option<u32> {
    let root = root_of(&objects.get(id)?.kind, id);
    let Kind::Child(Child::Resource(resource)) = &objects.get(root)?.kind else {
        return None;
    };
    Some(resource.misc)
}

/// 番号 `id` が、錠付きの共有の資源 (かそれを開いたもの) か。
///
/// # 契約
/// - 後: IDXGIKeyedMutex に答える資源なら真 @test(sake_d3d11_core::object::unknown::tests::only_a_keyed_resource_answers_the_keyed_mutex) @test(sake::guests d3d11keyed::the_default_host_matches_windows)
#[must_use]
pub fn keyed(objects: &Objects<Kind>, id: Id) -> bool {
    misc(objects, id).is_some_and(|misc| misc & MISC_KEYED != 0)
}

/// オブジェクト `id` の QueryInterface の形。
///
/// # 契約
/// - 拒む: オブジェクトか、見え方の資源か、子の装置が無い (内部の不変条件の違反)
/// - 後: 装置の子は、装置が SINGLETHREADED でなければ multithread @test(sake_d3d11_core::object::unknown::tests::a_query_answers_with_a_face_or_null) @test(sake::guests d3d10make::the_default_host_matches_windows)
///
/// # Errors
/// 表の不変条件の違反。
pub fn shape(objects: &Objects<Kind>, id: Id) -> Result<Shape, Halt> {
    let object = object_of(objects, id)?;
    if let Kind::Child(Child::View(view)) = &object.kind {
        let structured = misc(objects, view.resource).ok_or_else(|| missing("資源でないオブジェクト"))? & MISC_STRUCTURED != 0;
        return Ok(Shape::View(view.role, view.legacy(structured)));
    }
    // 装置は、状態の物を作るか D3D10 の装置として作ると、D3D10 の面に答える (guest/d3d11ctxten.golden)。
    if let Kind::Device(device) = &object.kind {
        return Ok(Shape::Device { ten: object.held().len() > 1, multithread: device.multithread() });
    }
    let guarded = matches!(object.kind, Kind::Child(_)) && {
        let device = objects.above(id, |kind| matches!(kind, Kind::Device(_))).ok_or_else(|| missing("DXGI のオブジェクトの持ち主に装置が無い"))?;
        matches!(&object_of(objects, device)?.kind, Kind::Device(device) if device.multithread())
    };
    Ok(object.kind.shape(guarded))
}
