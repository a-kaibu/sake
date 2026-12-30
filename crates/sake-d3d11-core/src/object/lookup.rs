//! 文脈 (ID3D11DeviceContext と、描画の段の方法を持つ ID3D10Device) の引き当て。
//!
//! 実機 (guest/d3d11use.golden・d3d10pipe.golden・d3d11ctxten.golden)。

use sake_core::end::Broken;
use sake_winapi::step::Halt;

use super::Kind;
use super::child::Child;
use super::device::Device;
use crate::cases::D3d11CoreCase;
use crate::faces::Face;
use crate::lives::{Id, Object, Objects};
use crate::pipeline::Pipeline;
use crate::ten::Profile;

pub(super) const fn missing(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 番号 `id` のオブジェクト。
///
/// # 契約
/// - 拒む: 表に無い番号 (内部の不変条件の違反)
/// - 後: その番号のオブジェクト @test(sake::guests d3d11device::the_default_host_matches_windows)
///
/// # Errors
/// 表に無い番号。
pub fn object_of(objects: &Objects<Kind>, id: Id) -> Result<&Object<Kind>, Halt> {
    objects.get(id).ok_or_else(|| missing("DXGI のオブジェクトが無い"))
}

/// 面 `this` の装置の番号と状態。
///
/// # 契約
/// - 拒む: 知らない面、装置でないオブジェクト
/// - 後: どの装置の面も同じ番号 @test(sake_d3d11_core::object::lookup::tests::only_a_device_answers_as_a_device) @test(sake::guests d3d11make::the_default_host_matches_windows)
pub fn device(objects: &Objects<Kind>, this: u32) -> Result<(Id, &Device), Halt> {
    let id = objects.id(this).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    let Kind::Device(device) = &object_of(objects, id)?.kind else {
        return Err(Halt::Refused(D3d11CoreCase::NotDevice.into()));
    };
    Ok((id, device))
}

/// 面 `this` の装置の D3D10 の段階。
///
/// # 契約
/// - 拒む: 装置でないか、9 の段 (測っていない)
/// - 後: D3D10 の装置は 10.0 か 10.1、D3D11 の装置の面は `Emulated` @test(sake_d3d11_core::object::lookup::tests::a_direct3d_11_device_is_emulated) @test(sake::guests d3d10lim::the_default_host_matches_windows)
pub fn profile(objects: &Objects<Kind>, this: u32) -> Result<Profile, Halt> {
    let (_, device) = device(objects, this)?;
    if !device.is_ten() {
        return Ok(Profile::Emulated);
    }
    Profile::of(device.level()).ok_or_else(|| Halt::Refused(D3d11CoreCase::FeatureLevel.into()))
}

/// 面 `this` (文脈か ID3D10Device) の文脈の番号。
///
/// # 契約
/// - 拒む: 知らない面、文脈でも描画の段の方法を持つ装置の面でもない
/// - 後: 文脈はそのまま。ID3D10Device の面は装置の直ちの文脈 (D3D10 の装置は最初の、D3D11 の装置は D3D10 の状態のための二つ目) @test(sake::guests d3d10pipe::the_default_host_matches_windows)
pub fn context(objects: &Objects<Kind>, this: u32) -> Result<Id, Halt> {
    let id = objects.id(this).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    let object = object_of(objects, id)?;
    match &object.kind {
        Kind::Child(Child::Context(_) | Child::Deferred(_)) => Ok(id),
        // ID3D10Device の描画の段の方法は、装置の直ちの文脈に効く。
        Kind::Device(device) if object.shown(Face::Device10) == Some(this) => {
            let at = usize::from(!device.is_ten());
            object.held().get(at).copied().ok_or_else(|| missing("装置の直ちの文脈が無い"))
        }
        Kind::Child(_) | Kind::Factory { .. } | Kind::Adapter { .. } | Kind::Output | Kind::SwapChain(_) | Kind::Device(_) => Err(Halt::Refused(D3d11CoreCase::NotContext.into())),
    }
}

/// 文脈 `id` が、今の状態の D3D のものでない文脈か (状態を書いても残らない)。
///
/// # 契約
/// - 拒む: 装置の無い文脈 (内部の不変条件の違反)
/// - 後: 遅延コンテキストは偽。D3D10 の装置は直ちの文脈だけが残り、D3D11 の装置は入れ替えた状態の方の文脈だけが残る @test(sake::guests d3d11ctxten::the_default_host_matches_windows)
pub fn detached(objects: &Objects<Kind>, id: Id) -> Result<bool, Halt> {
    let device = objects.above(id, |kind| matches!(kind, Kind::Device(_))).ok_or_else(|| missing("DXGI のオブジェクトの持ち主に装置が無い"))?;
    let holder = object_of(objects, device)?;
    let Kind::Device(found) = &holder.kind else {
        return Err(missing("装置の番号の相手が装置でない"));
    };
    if matches!(object_of(objects, id)?.kind, Kind::Child(Child::Deferred(_))) {
        return Ok(false);
    }
    let primary = holder.held().first().copied().ok_or_else(|| missing("装置の直ちの文脈が無い"))?;
    if found.is_ten() {
        return Ok(primary != id);
    }
    if holder.held().len() <= 1 {
        return Ok(false);
    }
    Ok(ten_current(objects, primary)? == (primary == id))
}

/// 直ちの文脈 `primary` の今の状態が、D3D10 の状態の物か。
///
/// # 契約
/// - 拒む: 状態の番号の相手が状態の物でない (内部の不変条件の違反)
/// - 後: 状態を入れ替えていなければ偽 @test(sake::guests d3d11ctxten::the_default_host_matches_windows)
pub fn ten_current(objects: &Objects<Kind>, primary: Id) -> Result<bool, Halt> {
    let Some(current) = pipeline(objects, primary)?.state else {
        return Ok(false);
    };
    let Kind::Child(Child::ContextState(stored)) = &object_of(objects, current)?.kind else {
        return Err(missing("文脈の状態の番号の相手が状態の物でない"));
    };
    Ok(stored.ten)
}

/// 文脈 `id` の状態。
///
/// # 契約
/// - 拒む: 文脈でないオブジェクト (内部の不変条件の違反)
/// - 後: 遅延コンテキストは記録している状態 @test(sake::guests d3d11deferred::the_default_host_matches_windows)
pub fn pipeline(objects: &Objects<Kind>, id: Id) -> Result<&Pipeline<Id>, Halt> {
    match &object_of(objects, id)?.kind {
        Kind::Child(Child::Context(pipeline)) => Ok(pipeline),
        Kind::Child(Child::Deferred(deferred)) => Ok(&deferred.pipeline),
        Kind::Child(_) | Kind::Factory { .. } | Kind::Adapter { .. } | Kind::Output | Kind::SwapChain(_) | Kind::Device(_) => Err(missing("文脈でないオブジェクト")),
    }
}

/// [`pipeline`] の書き換えられる形。状態の残らない文脈は `discarded` に覚え、呼び出しの終わりに状態を捨てる。
///
/// # 契約
/// - 拒む: 文脈でないオブジェクト (内部の不変条件の違反)
/// - 後: 返す状態への書き込みは、[`detached`] なら呼び出しの終わりに消える @test(sake::guests d3d11ctxten::the_default_host_matches_windows)
pub fn pipeline_mut<'a>(objects: &'a mut Objects<Kind>, discarded: &mut Option<Id>, id: Id) -> Result<&'a mut Pipeline<Id>, Halt> {
    if detached(objects, id)? {
        *discarded = Some(id);
    }
    match &mut objects.get_mut(id).ok_or_else(|| missing("DXGI のオブジェクトが無い"))?.kind {
        Kind::Child(Child::Context(pipeline)) => Ok(pipeline),
        Kind::Child(Child::Deferred(deferred)) => Ok(&mut deferred.pipeline),
        Kind::Child(_) | Kind::Factory { .. } | Kind::Adapter { .. } | Kind::Output | Kind::SwapChain(_) | Kind::Device(_) => Err(missing("文脈でないオブジェクト")),
    }
}

#[cfg(test)]
mod tests;
