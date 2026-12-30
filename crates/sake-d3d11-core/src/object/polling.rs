//! 問い合わせの答えの受け取り、資源の詳しさの下限、中身を捨てる方法、遅延コンテキストの作成。
//!
//! 実機 (guest/d3d11use.golden・d3d10objects.golden・d3d11tags.golden・d3d11deferred.golden)。

use sake_winapi::args::{ComObject, DataLength, Flags, Number, SingleBits};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::Kind;
use super::binding::query_at;
use super::child::Child;
use super::creating::{Created, Creating, Placed, placed, placing};
use super::lookup::{self, missing};
use super::making::{Making, Which};
use super::resources::found;
use crate::cases::D3d11CoreCase;
use crate::faces::Face;
use crate::lives::{Id, Objects};
use crate::query::{Ask, Data};
use crate::resource::{MISC_CLAMP, level_floor};

/// S_FALSE。
const S_FALSE: u32 = 1;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// DXGI_ERROR_INVALID_CALL。
const INVALID_CALL: u32 = 0x887A_0001;

/// 答えの受け取りが見る、オブジェクトの表と、時刻の周波数とゲストのメモリ。
pub struct Polling<'a> {
    /// オブジェクトの表。
    pub objects: &'a Objects<Kind>,
    /// 時刻の問い合わせが答える一秒の刻み。
    pub frequency: u64,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 受け取る先と大きさと旗。
struct Wanted {
    out: Va,
    len: u32,
    flags: u32,
    legacy: bool,
}

/// 問い合わせ `query` の答えを書く。
fn answered(mut polling: Polling<'_>, query: u32, wanted: &Wanted) -> Result<Answer, Halt> {
    let (_, query) = query_at(polling.objects, query)?;
    if wanted.out.get() == 0 && wanted.len != 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let bytes = match query.data(Ask { flags: wanted.flags, len: wanted.len }, polling.frequency, wanted.legacy) {
        Data::Bad => return Ok(Answer::new(E_INVALIDARG)),
        Data::Unready => return Ok(Answer::new(INVALID_CALL)),
        Data::Ready(bytes) => bytes,
    };
    if wanted.len != 0 {
        polling.guest.write(wanted.out, &bytes)?;
    }
    Ok(Answer::new(0))
}

/// ID3D11DeviceContext::GetData。
///
/// # 契約
/// - 拒む: 文脈と問い合わせでないか、書けない出力先
/// - 後: 遅延コンテキストは DXGI_ERROR_INVALID_CALL。大きさがあって出力先が NULL か、合わない旗か大きさは E_INVALIDARG、End の前は DXGI_ERROR_INVALID_CALL、他は大きさが 0 でなければ答えを書いて S_OK @test(sake_d3d11_core::object::polling::tests::data_is_ready_after_end) @test(sake::guests d3d11use::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn get_data(polling: Polling<'_>, (this, query, out, len, flags): (ComObject, ComObject, Va, DataLength, Flags)) -> Result<Answer, Halt> {
    let context = lookup::context(polling.objects, this.0)?;
    if matches!(lookup::object_of(polling.objects, context)?.kind, Kind::Child(Child::Deferred(_))) {
        return Ok(Answer::new(INVALID_CALL));
    }
    answered(polling, query.0, &Wanted { out, len: len.0, flags: flags.0, legacy: false })
}

/// ID3D10Asynchronous::GetData。
///
/// # 契約
/// - 拒む: 問い合わせでないか、書けない出力先
/// - 後: D3D11 と同じで、大きさは D3D10 のもの @test(sake_d3d11_core::object::polling::tests::data_is_ready_after_end) @test(sake::guests d3d10objects::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn get_data10(polling: Polling<'_>, (this, out, len, flags): (ComObject, Va, DataLength, Flags)) -> Result<Answer, Halt> {
    answered(polling, this.0, &Wanted { out, len: len.0, flags: flags.0, legacy: true })
}

/// 面 `this` の資源の、中身を持つ資源の番号。
fn resource(objects: &Objects<Kind>, this: ComObject) -> Result<Id, Halt> {
    let (_, root) = found(objects, this)?;
    if !matches!(lookup::object_of(objects, root)?.kind, Kind::Child(Child::Resource(_))) {
        return Err(Halt::Refused(D3d11CoreCase::NotResource.into()));
    }
    Ok(root)
}

/// ID3D11DeviceContext::GetResourceMinLOD。
///
/// # 契約
/// - 拒む: 文脈と資源でない
/// - 後: 最後に決まった下限 (単精度) @test(sake_d3d11_core::object::polling::tests::a_floor_is_kept_only_for_clamped_resources) @test(sake::guests d3d11tags::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn get_resource_min_lod(polling: Polling<'_>, (this, asked): (ComObject, ComObject)) -> Result<Answer, Halt> {
    lookup::context(polling.objects, this.0)?;
    let root = resource(polling.objects, asked)?;
    let Kind::Child(Child::Resource(found)) = &lookup::object_of(polling.objects, root)?.kind else {
        return Err(missing("資源でないオブジェクト"));
    };
    Ok(Answer::single(found.floor))
}

/// ID3D11DeviceContext::SetResourceMinLOD。
///
/// # 契約
/// - 拒む: 文脈と資源でない
/// - 後: 下限を持てる旗 (D3D11_RESOURCE_MISC_RESOURCE_CLAMP) のある資源の下限は渡した値。旗が無いか、正の無限大か非数なら前のまま @test(sake_d3d11_core::object::polling::tests::a_floor_is_kept_only_for_clamped_resources) @test(sake::guests d3d11tags::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn set_resource_min_lod(objects: &mut Objects<Kind>, (this, asked, floor): (ComObject, ComObject, SingleBits)) -> Result<Answer, Halt> {
    lookup::context(objects, this.0)?;
    let root = resource(objects, asked)?;
    if let Some(Kind::Child(Child::Resource(found))) = objects.get_mut(root).map(|object| &mut object.kind)
        && found.misc & MISC_CLAMP != 0
        && let Some(floor) = level_floor(floor.0)
    {
        found.floor = floor;
    }
    Ok(Answer::new(0))
}

/// ID3D11DeviceContext1::DiscardResource。
///
/// # 契約
/// - 拒む: 文脈と資源でない
/// - 後: 中身は残る (捨てた中身は決まっていない) @test(sake_d3d11_core::object::polling::tests::discarding_keeps_everything) @test(sake::guests d3d11later::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn discard_resource(polling: Polling<'_>, (this, asked): (ComObject, ComObject)) -> Result<Answer, Halt> {
    lookup::context(polling.objects, this.0)?;
    resource(polling.objects, asked)?;
    Ok(Answer::new(0))
}

/// 面 `this` の文脈に、見え方 `view` があるか確かめる。
fn viewed(objects: &Objects<Kind>, this: ComObject, view: ComObject) -> Result<Answer, Halt> {
    lookup::context(objects, this.0)?;
    let id = objects.id(view.0).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    if !matches!(lookup::object_of(objects, id)?.kind, Kind::Child(Child::View(_))) {
        return Err(Halt::Refused(D3d11CoreCase::NotView.into()));
    }
    Ok(Answer::new(0))
}

/// ID3D11DeviceContext1::DiscardView。
///
/// # 契約
/// - 拒む: 文脈と見え方でない
/// - 後: 中身は残る @test(sake_d3d11_core::object::polling::tests::discarding_keeps_everything) @test(sake::guests d3d11later::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn discard_view(polling: Polling<'_>, (this, view): (ComObject, ComObject)) -> Result<Answer, Halt> {
    viewed(polling.objects, this, view)
}

/// ID3D11DeviceContext1::DiscardView1。
///
/// # 契約
/// - 拒む: 文脈と見え方でない
/// - 後: 範囲を読まず、中身は残る @test(sake_d3d11_core::object::polling::tests::discarding_keeps_everything) @test(sake::guests d3d11later::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn discard_view1(polling: Polling<'_>, (this, view, _rects, _count): (ComObject, ComObject, Va, Number)) -> Result<Answer, Halt> {
    viewed(polling.objects, this, view)
}

/// ID3D11Device::CreateDeferredContext。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先
/// - 後: SINGLETHREADED の装置は DXGI_ERROR_INVALID_CALL、旗は E_INVALIDARG、出力先が NULL なら作らず S_FALSE。他は参照 1 の遅延コンテキストを書いて S_OK @test(sake_d3d11_core::object::polling::tests::a_deferred_context_needs_a_multithread_device) @test(sake::guests d3d11deferred::the_default_host_matches_windows)
pub struct CreateDeferredContext;

impl Operation for CreateDeferredContext {
    type Args = (ComObject, Flags, Va);
    type State<'a> = Creating<'a>;
    type Ask = Making;
    type Next = Placed;

    fn start(creating: Creating<'_>, (this, flags, out): Self::Args) -> Created {
        let (device, state) = lookup::device(creating.objects, this.0)?;
        let answer = if !state.multithread() {
            INVALID_CALL
        } else if flags.0 != 0 {
            E_INVALIDARG
        } else if out.get() == 0 {
            S_FALSE
        } else {
            let which = Which::New { kind: Box::new(Kind::Child(Child::Deferred(Box::default()))), parents: vec![device], held: Vec::new() };
            return Ok(Step::Ask(Making { which, face: Face::Main, then: None }, placing(out)));
        };
        Ok(Step::Done(Answer::new(answer)))
    }

    fn resume(creating: Creating<'_>, next: Placed, address: u32) -> Created {
        placed(creating, next, address)
    }
}

#[cfg(test)]
mod tests;
