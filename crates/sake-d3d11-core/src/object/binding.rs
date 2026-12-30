//! シェーダの段の口への結び付けと、口の物の引き渡し。
//!
//! 実機 (guest/d3d11use.golden): 結び付けは見せる参照の数を変えず (内の参照で生かす)、Get は見せる参照を一つ増やす。

use kome::ThreadId;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Ask, Halt};

use super::Kind;
use super::child::Child;
use super::commands::Command;
use super::shaping::keyed;
use super::lookup::{self, missing};
use super::resources::{found, root_of};
use crate::address::{self, Slots};
use crate::cases::D3d11CoreCase;
use crate::dxbc::Stage;
use crate::lives::{Id, Objects, Refused};
use crate::pipeline::{Exchange, Slot};
use crate::resource::Shape;
use crate::sharing::Mutex;
use crate::states::Class;

mod getting;
mod input;
mod issuing;
mod mapping;
pub(in crate::object) mod outputs;
mod queries;
mod views;
mod setting;
mod shaders;
mod state;
pub use getting::{GetConstantBuffers, GetConstantBuffers1, GetConstantBuffers10, GetSamplers, GetSamplers10, GetShaderResources, GetShaderResources10, Handing};
pub use outputs::{ClearState, Flush, SetRenderTargets, SetRenderTargetsAndViews, SetUnorderedViews};
pub use views::{GetRenderTargets, GetRenderTargets10, GetRenderTargetsAndViews, GetUnorderedViews};
pub use issuing::{ClearDepthStencilView, ClearRenderTargetView, ClearUnorderedAccessViewFloat, ClearUnorderedAccessViewUint, ClearView, CopyResource, CopyStructureCount, CopySubresourceRegion, CopySubresourceRegion1, Dispatch, DispatchIndirect, Draw, DrawIndexed, DrawIndexedInstanced, DrawIndexedInstancedIndirect, DrawInstanced, DrawInstancedIndirect, GenerateMips, ResolveSubresource, Rows, UpdateSubresource, UpdateSubresource1, gather, read_box};
pub use mapping::{DescribeSurface, FinishCommandList, Finishing, Map, MapBuffer10, MapLine10, MapPlane10, MapSurface, MapVolume10, Mapping, Reserving, Sealing, Unmap, UnmapBuffer10, UnmapSurface, UnmapTexture10};
pub use input::{GetIndexBuffer, GetIndexBuffer10, GetStreamTargets, GetStreamTargets10, GetVertexBuffers, GetVertexBuffers10, SetIndexBuffer, SetStreamTargets, SetVertexBuffers, SetVertexBuffers10};
pub use shaders::{GetInputLayout, GetInputLayout10, GetShader, GetShader10, SetInputLayout, SetShader, SetShader10, TenStage};
pub use state::{GetBlendState, GetBlendState10, GetDepthStencilState, GetDepthStencilState10, GetRasterState, GetRasterState10, SetBlendState, SetDepthStencilState, SetRasterState};
pub(super) use queries::query_at;
pub use queries::{Begin, Begin10, End, End10, ExecuteCommandList, Executing, GetPredication, GetPredication10, SetPredication};
pub use setting::{SetConstantBuffers, SetConstantBuffers1, SetSamplers, SetShaderResources};
#[cfg(test)]
mod tests;

/// シェーダの段を型で表す。
pub trait Staged: 'static {
    /// 段。
    const STAGE: Stage;
}

/// 段の型を並べる。
macro_rules! stages {
    ($($name:ident = $stage:ident, $doc:literal;)*) => {$(
        #[doc = $doc]
        pub struct $name;

        impl Staged for $name {
            const STAGE: Stage = Stage::$stage;
        }
    )*};
}

stages! {
    Vertex = Vertex, "頂点シェーダの段。";
    Hull = Hull, "ハルシェーダの段。";
    Domain = Domain, "ドメインシェーダの段。";
    Geometry = Geometry, "ジオメトリシェーダの段。";
    Pixel = Pixel, "ピクセルシェーダの段。";
    Compute = Compute, "計算シェーダの段。";
}

/// 口の操作が見る、オブジェクトの表と錠とゲストのメモリ。
pub struct Binding<'a> {
    /// オブジェクトの表。
    pub objects: &'a mut Objects<Kind>,
    /// 状態が残らないので、呼び出しの終わりに状態を捨てる文脈。
    pub discarded: &'a mut Option<Id>,
    /// 錠付きの共有の資源の番号と、その錠。
    pub mutexes: &'a BTreeMap<Id, Mutex<Id, ThreadId>>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 口から外れた物の内の参照を、並びの順に手放す頼み。
#[derive(Debug)]
pub struct Dropping(pub Vec<Id>);

impl Ask for Dropping {
    type Reply = ();
}

/// 文脈に命令を順に出してから、外れた物の内の参照を手放す頼み。
#[derive(Debug)]
pub struct Rebinding {
    /// 命令を出す文脈。
    pub context: Id,
    /// 順番に意味のある命令。
    pub commands: Vec<Command>,
    /// 口から外れた物。
    pub released: Vec<Id>,
}

impl Ask for Rebinding {
    type Reply = ();
}

/// 口の物を手放した後。
#[derive(Clone, Debug, Save)]
pub struct Dropped;

/// 面 `this` の文脈と、口の番号の範囲を確かめる。
fn slots_of(binding: &Binding<'_>, this: ComObject, limit: u32, (start, count): (u32, u32)) -> Result<Id, Halt> {
    let context = lookup::context(binding.objects, this.0)?;
    if (Slots { start, count }).fits(limit) { Ok(context) } else { Err(Halt::Refused(D3d11CoreCase::OutsideSlots.into())) }
}

/// ゲストの `count` 個のポインタの並び。`count` が 0 なら読まない。
fn pointers(guest: &mut Guest<'_>, list: Va, count: u32) -> Result<Vec<u32>, Halt> {
    let len = address::words(count).ok_or_else(|| Halt::Refused(D3d11CoreCase::BadPointer.into()))?;
    if len == 0 {
        return Ok(Vec::new());
    }
    let bytes = guest.read_vec(list, len)?;
    Ok(bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect())
}

/// 番号 `id` が、錠を持っていない錠付きの資源か。
fn locked_out(binding: &Binding<'_>, id: Id) -> bool {
    let Some(object) = binding.objects.get(id) else {
        return false;
    };
    let root = root_of(&object.kind, id);
    keyed(binding.objects, root) && !binding.mutexes.get(&root).is_some_and(|mutex| mutex.holds(id))
}

/// 口 `slot` の物を `new` に替える。新しい物を持ち、外れた物は `released` に足す。
fn attach(binding: &mut Binding<'_>, context: Id, slot: Slot, new: Option<Id>, released: &mut Vec<Id>) -> Result<(), Halt> {
    // 錠を持たないバッファは頂点・番号・定数・流し出す先に結べない (guest/d3d11keyedbind.golden)。
    let new = new.filter(|id| !matches!(slot, Slot::Vertex(_) | Slot::Index | Slot::Constants(..) | Slot::Stream(_)) || !locked_out(binding, *id));
    let Exchange { held, released: old } = lookup::pipeline_mut(binding.objects, binding.discarded, context)?.exchange(slot, new);
    if let Some(held) = held {
        binding.objects.hold(held).map_err(uncounted)?;
    }
    released.extend(old);
    Ok(())
}

/// 内の参照を数えられない訳。
const fn uncounted(why: Refused) -> Halt {
    match why {
        Refused::Full => Halt::Exhausted(kome::Resource::Objects),
        Refused::Missing => missing("DXGI のオブジェクトが無い"),
        Refused::NotHeld => missing("内の参照が無いオブジェクトを手放す"),
    }
}

/// 面 `this` の、種類 `class` の状態の物 (NULL は空)。
fn state_object(binding: &Binding<'_>, this: u32, class: Class) -> Result<Option<Id>, Halt> {
    if this == 0 {
        return Ok(None);
    }
    let id = binding.objects.id(this).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    match binding.objects.get(id).map(|object| &object.kind) {
        Some(Kind::Child(Child::State(state))) if state.class == class => Ok(Some(id)),
        _ => Err(Halt::Refused(D3d11CoreCase::NotState.into())),
    }
}

/// 面 `this` の、旗 `bind` を持つバッファ (NULL は空)。
fn buffer(binding: &Binding<'_>, this: u32, bind: u32) -> Result<Option<Id>, Halt> {
    if this == 0 {
        return Ok(None);
    }
    let (id, root) = found(binding.objects, ComObject(this))?;
    let Some(Kind::Child(Child::Resource(resource))) = binding.objects.get(root).map(|object| &object.kind) else {
        return Err(Halt::Refused(D3d11CoreCase::NotResource.into()));
    };
    if resource.shape != Shape::Buffer {
        return Err(Halt::Refused(D3d11CoreCase::NotResource.into()));
    }
    if resource.bind & bind == 0 { Err(Halt::Refused(D3d11CoreCase::BufferBind.into())) } else { Ok(Some(id)) }
}
