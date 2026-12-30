//! 文脈 (ID3D11DeviceContext と、描画の段の方法を持つ ID3D10Device) の引き当てと、オブジェクトを指さない文脈の状態の方法。
//!
//! 実機 (guest/d3d11use.golden・d3d11slots.golden・d3d10pipe.golden・d3d11ctxten.golden)。

use sake_winapi::args::{ComObject, Number, ValueType};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::Kind;
use super::child::Child;
use super::lookup::{context, object_of, pipeline, pipeline_mut};
use crate::cases::D3d11CoreCase;
use crate::lives::{Id, Objects};

#[cfg(test)]
mod tests;

/// S_OK。
const S_OK: u32 = 0;

/// D3D11_DEVICE_CONTEXT_DEFERRED。
const DEFERRED: u32 = 1;

/// 文脈の状態の方法が見る、オブジェクトの表と、捨てる文脈と、ゲストのメモリ。
pub struct Contexts<'a> {
    /// オブジェクトの表。
    pub objects: &'a mut Objects<Kind>,
    /// この呼び出しで状態を書いた、状態を残さない文脈。
    pub discarded: &'a mut Option<Id>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// ID3D11DeviceContext::GetType。
///
/// # 契約
/// - 拒む: 文脈でない
/// - 後: 遅延コンテキストは D3D11_DEVICE_CONTEXT_DEFERRED、他は 0 @test(sake::guests d3d11deferred::the_default_host_matches_windows)
pub fn get_type(view: Contexts<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let id = context(view.objects, this.0)?;
    let deferred = matches!(object_of(view.objects, id)?.kind, Kind::Child(Child::Deferred(_)));
    Ok(Answer::new(if deferred { DEFERRED } else { S_OK }))
}

/// ID3D11DeviceContext::GetContextFlags と、ID3D11DeviceContext2 の EndEvent。
///
/// # 契約
/// - 拒む: 文脈でない
/// - 後: 0 @test(sake::guests d3d11later::the_default_host_matches_windows)
pub fn context_word(view: Contexts<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    context(view.objects, this.0)?;
    Ok(Answer::new(S_OK))
}

/// ID3D11DeviceContext2::SetMarkerInt。
///
/// # 契約
/// - 拒む: 文脈でない
/// - 後: 0 (印を受ける相手は居ない) @test(sake::guests d3d11later::the_default_host_matches_windows)
pub fn mark_with_number(view: Contexts<'_>, (this, _name, _number): (ComObject, Va, Number)) -> Result<Answer, Halt> {
    context(view.objects, this.0)?;
    Ok(Answer::new(S_OK))
}

/// ID3DUserDefinedAnnotation の BeginEvent と EndEvent。
///
/// # 契約
/// - 拒む: 知らない面
/// - 後: -1 (印を受ける相手が居ないので、深さは数えない) @test(sake::guests d3d11later::the_default_host_matches_windows)
pub fn annotation_end(view: Contexts<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    view.objects.id(this.0).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    Ok(Answer::new(u32::MAX))
}

/// ID3DUserDefinedAnnotation::BeginEvent。
///
/// # 契約
/// - 拒む: 知らない面
/// - 後: -1 @test(sake::guests d3d11later::the_default_host_matches_windows)
pub fn annotation_begin(view: Contexts<'_>, (this, _name): (ComObject, Va)) -> Result<Answer, Halt> {
    annotation_end(view, (this,))
}

/// ID3DUserDefinedAnnotation::SetMarker。
///
/// # 契約
/// - 拒む: 知らない面
/// - 後: 0 @test(sake::guests d3d11later::the_default_host_matches_windows)
pub fn annotation_mark(view: Contexts<'_>, (this, _name): (ComObject, Va)) -> Result<Answer, Halt> {
    annotation_status(view, (this,))
}

/// ID3DUserDefinedAnnotation::GetStatus。
///
/// # 契約
/// - 拒む: 知らない面
/// - 後: 偽 @test(sake::guests d3d11later::the_default_host_matches_windows)
pub fn annotation_status(view: Contexts<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    view.objects.id(this.0).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    Ok(Answer::new(S_OK))
}

/// ID3D11DeviceContext::IASetPrimitiveTopology。
///
/// # 契約
/// - 拒む: 文脈でない
/// - 後: 頂点のつなぎ方が渡した語 (どの値でも) @test(sake::guests d3d11slots::the_default_host_matches_windows)
pub fn ia_set_primitive_topology(view: Contexts<'_>, (this, topology): (ComObject, ValueType)) -> Result<Answer, Halt> {
    let id = context(view.objects, this.0)?;
    pipeline_mut(view.objects, view.discarded, id)?.topology = topology.0;
    Ok(Answer::new(S_OK))
}

/// ID3D11DeviceContext::IAGetPrimitiveTopology。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先
/// - 後: 頂点のつなぎ方を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
pub fn ia_get_primitive_topology(mut view: Contexts<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let id = context(view.objects, this.0)?;
    let known = pipeline(view.objects, id)?.topology;
    view.guest.write(out, &known.to_le_bytes())?;
    Ok(Answer::new(S_OK))
}
