//! ID3D11ClassLinkage と ID3D11ClassInstance を作る。
//!
//! 実機 (guest/d3d11linkage.golden)。

use sake_winapi::args::{ComObject, Index, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::Kind;
use super::child::Child;
use super::creating::{Created, Creating, Placed, placed, placing};
use super::lookup::{device, missing};
use super::making::{Making, Which};
use crate::cases::D3d11CoreCase;
use crate::faces::Face;
use crate::linkage::{Instance, Names, Offsets};
use crate::lives::{Id, Objects};

#[cfg(test)]
mod tests;

/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// 読む名前の長さの上限。
const LONGEST_NAME: usize = 4096;

/// インスタンスを作る関数が見る、オブジェクトの表とゲストのメモリ。結び付きは名前を覚えるので書き換える。
pub struct Linking<'a> {
    /// オブジェクトの表。
    pub objects: &'a mut Objects<Kind>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// インスタンスの作り方。
#[derive(Clone, Copy)]
enum Wanted {
    /// 名前の番号で尋ねる。
    Looked(u32),
    /// 型の名前とずれから作る。
    Created(Offsets),
}

/// 面 `this` の結び付きと、その番号。
fn linkage(objects: &mut Objects<Kind>, this: ComObject) -> Result<(Id, &mut Names), Halt> {
    let id = objects.id(this.0).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    let Some(Kind::Child(Child::Linkage(names))) = objects.get_mut(id).map(|object| &mut object.kind) else {
        return Err(Halt::Refused(D3d11CoreCase::NotInstance.into()));
    };
    Ok((id, names))
}

/// 結び付き `this` の名前から作るインスタンスを `out` へ作る。作れない引数は E_INVALIDARG で、何も書かない。
fn instance(mut linking: Linking<'_>, wanted: Wanted, (this, name, out): (ComObject, Va, Va)) -> Created {
    let name = linking.guest.c_string(name, LONGEST_NAME)?.ok_or_else(|| Halt::Refused(D3d11CoreCase::BadPointer.into()))?;
    let (id, names) = linkage(linking.objects, this)?;
    let made: Option<Instance> = match wanted {
        Wanted::Looked(index) => names.looked(&name, index),
        Wanted::Created(offsets) => names.created(&name, offsets),
    };
    let Some(made) = made else {
        return Ok(Step::Done(Answer::new(E_INVALIDARG)));
    };
    let device = linking.objects.above(id, |kind| matches!(kind, Kind::Device(_))).ok_or_else(|| missing("DXGI のオブジェクトの持ち主に装置が無い"))?;
    let which = Which::New { kind: Box::new(Kind::Child(Child::Instance(id, Box::new(made)))), parents: vec![device], held: vec![id] };
    Ok(Step::Ask(Making { which, face: Face::Main, then: None }, placing(out)))
}

/// 見せた面の番地を出力先へ書く。
fn written(linking: Linking<'_>, next: Placed, address: u32) -> Created {
    placed(Creating { objects: linking.objects, guest: linking.guest }, next, address)
}

/// ID3D11Device::CreateClassLinkage。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先
/// - 後: 参照 1 の結び付きで S_OK @test(sake::guests d3d11linkage::the_default_host_matches_windows) @test(sake_d3d11_core::object::linking::tests::a_linkage_belongs_to_its_device)
pub struct CreateClassLinkage;

impl Operation for CreateClassLinkage {
    type Args = (ComObject, Va);
    type State<'a> = Creating<'a>;
    type Ask = Making;
    type Next = Placed;

    fn start(creating: Creating<'_>, (this, out): Self::Args) -> Created {
        let (device, _) = device(creating.objects, this.0)?;
        let which = Which::New { kind: Box::new(Kind::Child(Child::Linkage(Box::default()))), parents: vec![device], held: Vec::new() };
        Ok(Step::Ask(Making { which, face: Face::Main, then: None }, placing(out)))
    }

    fn resume(creating: Creating<'_>, next: Placed, address: u32) -> Created {
        placed(creating, next, address)
    }
}

/// ID3D11ClassLinkage::GetClassInstance。
///
/// # 契約
/// - 拒む: 結び付きでないか、読み書きできない番地
/// - 後: 0xFFFF より小さい番号なら、その名前の参照 1 のインスタンスで S_OK、他は E_INVALIDARG @test(sake::guests d3d11linkage::the_default_host_matches_windows)
pub struct GetClassInstance;

impl Operation for GetClassInstance {
    type Args = (ComObject, Va, Index, Va);
    type State<'a> = Linking<'a>;
    type Ask = Making;
    type Next = Placed;

    fn start(linking: Linking<'_>, (this, name, index, out): Self::Args) -> Created {
        instance(linking, Wanted::Looked(index.0), (this, name, out))
    }

    fn resume(linking: Linking<'_>, next: Placed, address: u32) -> Created {
        written(linking, next, address)
    }
}

/// ID3D11ClassLinkage::CreateClassInstance。
///
/// # 契約
/// - 拒む: 結び付きでないか、読み書きできない番地
/// - 後: 口の数の中のずれなら、その型の参照 1 のインスタンスで S_OK、他は E_INVALIDARG @test(sake::guests d3d11linkage::the_default_host_matches_windows)
pub struct CreateClassInstance;

impl Operation for CreateClassInstance {
    type Args = (ComObject, Va, Number, Number, Number, Number, Va);
    type State<'a> = Linking<'a>;
    type Ask = Making;
    type Next = Placed;

    fn start(linking: Linking<'_>, (this, name, buffer, vector, texture, sampler, out): Self::Args) -> Created {
        let offsets = Offsets { buffer: buffer.0, vector: vector.0, texture: texture.0, sampler: sampler.0 };
        instance(linking, Wanted::Created(offsets), (this, name, out))
    }

    fn resume(linking: Linking<'_>, next: Placed, address: u32) -> Created {
        written(linking, next, address)
    }
}
