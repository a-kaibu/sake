//! ID3D11ClassLinkage と ID3D11ClassInstance。

use sake_d3d11_core::faces::Face;
use sake_d3d11_core::linkage::{Instance, Offsets, copied};
use sake_d3d11_core::lives::Id;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Index, Number};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use super::Kind as Child;
use crate::d3d11::cases::D3d11Case;
use crate::dxgi::object::{Kind, face, make, put, put_words};
use crate::dxgi::{Dxgi, E_INVALIDARG};

/// 読む名前の長さの上限。
const LONGEST_NAME: usize = 4096;

/// インスタンスの作り方。
#[derive(Clone, Copy)]
enum Wanted {
    /// 名前の番号で尋ねる。
    Looked(u32),
    /// 型の名前とずれから作る。
    Created(Offsets),
}

impl Dxgi {
    /// 装置 `device` のクラスの結び付き `this` の番号。
    ///
    /// # 契約
    /// - 拒む: この装置の結び付きでなければ `End`
    /// - 後: 番号 @test(sake::guests d3d11linkage::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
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

/// ID3D11Device::CreateClassLinkage。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 参照 1 の結び付きで S_OK @test(sake::guests d3d11linkage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn create_class_linkage(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreateClassLinkage";
    let device = ctx.dll().device(API, this.0)?.0;
    let made = make(ctx, Kind::Child(Child::Linkage(Box::default())), vec![device], Vec::new())?;
    put(ctx, API, out.get(), &made.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// 結び付き `this` の名前の番号から作るインスタンスを `out` へ書く。作れない引数は E_INVALIDARG で、何も書かない。
///
/// # 契約
/// - 拒む: 結び付きでないか、読み書きできない番地なら `End`
/// - 後: 参照 1 のインスタンスで S_OK、作れなければ E_INVALIDARG @test(sake::guests d3d11linkage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, (ComObject, Va, Va), Wanted) -> Result<Reply, End>)]
fn instance(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (this, name, out): (ComObject, Va, Va), wanted: Wanted) -> Result<Reply, End> {
    let linkage = ctx.dll().id(api, this.0)?;
    let device = ctx.dll().device_of(linkage)?;
    let name = abi::read_c_string(ctx.process(), ctx.env(), name, LONGEST_NAME).or_unsupported(api, D3d11Case::BadPointer)?;
    let name = name.ok_or(unsupported(api, D3d11Case::BadPointer))?;
    let Kind::Child(Child::Linkage(names)) = &mut ctx.dll_mut().object_mut(linkage)?.kind else {
        return Err(unsupported(api, D3d11Case::ClassLinkage));
    };
    let made = match wanted {
        Wanted::Looked(index) => names.looked(name.as_ref(), index),
        Wanted::Created(offsets) => names.created(name.as_ref(), offsets),
    };
    let Some(made) = made else {
        return Ok(Reply::Return(E_INVALIDARG));
    };
    let made = make(ctx, Kind::Child(Child::Instance(linkage, Box::new(made))), vec![device], vec![linkage])?;
    put(ctx, api, out.get(), &made.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11ClassLinkage::GetClassInstance。
///
/// # 契約
/// - 拒む: [`instance`] の拒むもの
/// - 後: 0xFFFF より小さい番号なら、その名前のインスタンス @test(sake::guests d3d11linkage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_class_instance(ctx: &mut Ctx<'_, '_, Dxgi>, (this, name, index, out): (ComObject, Va, Index, Va)) -> Result<Reply, End> {
    instance(ctx, "ID3D11ClassLinkage::GetClassInstance", (this, name, out), Wanted::Looked(index.0))
}

/// ID3D11ClassLinkage::CreateClassInstance。
///
/// # 契約
/// - 拒む: [`instance`] の拒むもの
/// - 後: 口の数の中のずれなら、その型のインスタンス @test(sake::guests d3d11linkage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Number, Number, Number, Number, Va)) -> Result<Reply, End>)]
pub(super) fn create_class_instance(ctx: &mut Ctx<'_, '_, Dxgi>, (this, name, buffer, vector, texture, sampler, out): (ComObject, Va, Number, Number, Number, Number, Va)) -> Result<Reply, End> {
    let offsets = Offsets { buffer: buffer.0, vector: vector.0, texture: texture.0, sampler: sampler.0 };
    instance(ctx, "ID3D11ClassLinkage::CreateClassInstance", (this, name, out), Wanted::Created(offsets))
}

/// ID3D11ClassInstance::GetClassLinkage。
///
/// # 契約
/// - 拒む: インスタンスでないか、書けない出力先なら `End`
/// - 後: 参照を一つ足した結び付き @test(sake::guests d3d11linkage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を足した後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn instance_linkage(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11ClassInstance::GetClassLinkage";
    let (linkage, _) = ctx.dll().instance(API, this.0)?;
    ctx.dll_mut().retain(linkage)?;
    let address = face(ctx, linkage, Face::Main)?;
    put(ctx, API, out.get(), &address.to_le_bytes())?;
    Ok(Reply::Return(0))
}

/// ID3D11ClassInstance::GetDesc。
///
/// # 契約
/// - 拒む: インスタンスでないか、書けない出力先なら `End`
/// - 後: 説明の 8 語 @test(sake::guests d3d11linkage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn instance_desc(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11ClassInstance::GetDesc";
    let desc = ctx.dll().instance(API, this.0)?.1.desc;
    put_words(ctx, API, out, desc)?;
    Ok(Reply::Return(0))
}

/// 名前を `room` のバイト数の `into` へ写し、終わりの 0 を含む長さを `room` へ書く。
///
/// # 契約
/// - 拒む: 読み書きできない番地なら `End`
/// - 後: `into` が NULL でなければ入る分と 0、長さは名前の長さより一つ多い @test(sake::guests d3d11linkage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, &[u8], (Va, Va)) -> Result<Reply, End>)]
fn named(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, name: &[u8], (into, room): (Va, Va)) -> Result<Reply, End> {
    let bad = || unsupported(api, D3d11Case::BadPointer);
    let given: u32 = abi::read_value(ctx.process(), ctx.env(), room).or_unsupported(api, D3d11Case::BadPointer)?;
    if into.get() != 0 {
        put(ctx, api, into.get(), &copied(name, given))?;
    }
    let length = u32::try_from(name.len()).ok().and_then(|length| length.checked_add(1)).ok_or_else(bad)?;
    put(ctx, api, room.get(), &length.to_le_bytes())?;
    Ok(Reply::Return(0))
}

/// ID3D11ClassInstance::GetInstanceName。
///
/// # 契約
/// - 拒む: インスタンスでないか、[`named`] の拒むもの
/// - 後: 尋ねた名前 (型から作ったものは空) @test(sake::guests d3d11linkage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn instance_name(ctx: &mut Ctx<'_, '_, Dxgi>, (this, into, room): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11ClassInstance::GetInstanceName";
    let name = ctx.dll().instance(API, this.0)?.1.name.clone();
    named(ctx, API, &name, (into, room))
}

/// ID3D11ClassInstance::GetTypeName。
///
/// # 契約
/// - 拒む: インスタンスでないか、[`named`] の拒むもの
/// - 後: 型の名前 (名前で尋ねたものは空) @test(sake::guests d3d11linkage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn instance_type_name(ctx: &mut Ctx<'_, '_, Dxgi>, (this, into, room): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11ClassInstance::GetTypeName";
    let kind = ctx.dll().instance(API, this.0)?.1.kind.clone();
    named(ctx, API, &kind, (into, room))
}
