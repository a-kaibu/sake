//! 資源に共通の方法: QueryInterface、GetDevice、GetContainer、私有のデータ、優先の度合い。
//!
//! 実機 (guest/d3d8init.golden・d3d8lock.golden): QueryInterface は自分のインターフェイスと IUnknown (テクスチャとバッファは
//! IDirect3DResource8 も) に同じ番地を渡す。面と立体の段は IDirect3DResource8 を持たない。

use sake_winapi::args::{ComObject, Number};
use sake_winapi::guest::{Guest, Va};
use sake_core::end::Broken;
use sake_winapi::step::{Answer, Halt};

use super::cases::D3d8Case;
use super::words::{read_words, write_words};
use crate::common::lives::{Refused, keeper, retain};
use crate::common::table::{Counting, Object, Table};
use crate::common::{D3D_OK, Guid, IID_UNKNOWN, NOINTERFACE};

mod private;
#[cfg(test)]
pub(super) mod tests;

pub use self::private::{free_private_data, get_private_data, set_private_data};

/// D3DPOOL_MANAGED。
const POOL_MANAGED: u32 = 1;

/// IDirect3DResource8 である物の知ること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resource {
    /// D3DRESOURCETYPE。
    pub kind: u32,
    /// 置き場所 (D3DPOOL)。中身の無いテクスチャは `None`。
    pub pool: Option<u32>,
}

/// GetContainer の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    /// テクスチャの段。テクスチャが入れ物。
    Level(u32),
    /// 自分の中身を持つ面。持ち主の装置が入れ物。
    Surface,
    /// 面でも段でもない。
    Other,
}

/// 資源の方法が種類に尋ねること。
pub trait Described: Counting<Vec<u8>> {
    /// QueryInterface で渡すインターフェイスの、IUnknown の他の番号。
    fn identities(&self) -> &'static [Guid];

    /// IDirect3DResource8 ならその中身。
    fn resource(&self) -> Option<Resource>;

    /// 入れ物。
    fn container(&self) -> Container;

    /// IDirect3D8 か。
    fn is_factory(&self) -> bool;
}

/// この方法の借りる状態。
pub struct Resourcing<'a, K> {
    /// オブジェクトの表。
    pub objects: &'a mut Table<K>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 扱わない使い方で止まる。
fn refused(case: D3d8Case) -> Halt {
    Halt::Refused(case.into())
}

/// 数えられない訳の止まり方。
pub(super) fn stopped(refused_by: Refused) -> Halt {
    match refused_by {
        Refused::Missing => refused(D3d8Case::NotDirect3dObject),
        Refused::Full => Halt::Exhausted(kome::Resource::Objects),
        Refused::NotPinned => Halt::Broken(Broken::State("留めていない Direct3D 8 のオブジェクト")),
        Refused::Lent => Halt::Broken(Broken::State("Direct3D 8 の面は DC を貸さない")),
        Refused::Broken(why) => Halt::Broken(Broken::State(why)),
    }
}

/// 番地 `this` のオブジェクト。
fn object<K>(objects: &Table<K>, this: u32) -> Result<&Object<K>, Halt> {
    objects.get(&this).ok_or_else(|| refused(D3d8Case::NotDirect3dObject))
}

/// [`object`] を書き換えられる形で。
fn object_mut<K>(objects: &mut Table<K>, this: u32) -> Result<&mut Object<K>, Halt> {
    objects.get_mut(&this).ok_or_else(|| refused(D3d8Case::NotDirect3dObject))
}

/// 資源 `this` の持ち主の装置。段はテクスチャの持ち主。
fn owner<K: Described>(objects: &Table<K>, this: u32) -> Result<u32, Halt> {
    object(objects, keeper(objects, this))?.owner.ok_or_else(|| refused(D3d8Case::NotDirect3dObject))
}

/// オブジェクト `object` の参照を増やして、番地を `out` へ書く。
///
/// # 契約
/// - 拒む: オブジェクトでないか、書けなければ止まる
/// - 後: 参照が一つ増え、番地を書いて D3D_OK @test(sake_d3d9_core::d3d8::resource::tests::the_device_comes_with_a_reference)
/// - 失敗: 変えうる objects — 参照を増やした後で書けずに止まる
fn give<K: Described>(objects: &mut Table<K>, guest: &mut Guest<'_>, object: u32, out: Va) -> Result<Answer, Halt> {
    retain(objects, object).map_err(stopped)?;
    write_words(guest, out, &[object])?;
    Ok(Answer::new(D3D_OK))
}

/// オブジェクト `this` の、番号 `iid` (番地) のインターフェイスを `out` へ書く。
///
/// # 契約
/// - 拒む: オブジェクトでない、読めない番号、書けない出力先なら止まる
/// - 後: 持つインターフェイスなら参照を増やした同じ番地で D3D_OK、他は NULL を書いて E_NOINTERFACE @test(sake_d3d9_core::d3d8::resource::tests::only_known_interfaces_are_given)
/// - 失敗: 変えうる objects — 参照を増やした後で書けずに止まる
fn identify<K: Described>(objects: &mut Table<K>, guest: &mut Guest<'_>, this: u32, iid: Va, out: Va) -> Result<Answer, Halt> {
    let wanted = read_words(guest, iid)?;
    if wanted == IID_UNKNOWN || object(objects, this)?.kind.identities().contains(&wanted) {
        return give(objects, guest, this, out);
    }
    write_words(guest, out, &[0])?;
    Ok(Answer::new(NOINTERFACE))
}

/// IUnknown::QueryInterface。
///
/// # 契約
/// - 拒む: オブジェクトでない、読めない番号、書けない出力先なら止まる
/// - 後: [`identify`] の答え @test(sake_d3d9_core::d3d8::resource::tests::only_known_interfaces_are_given)
pub fn query_interface<K: Described>(state: Resourcing<'_, K>, (this, iid, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    identify(objects, &mut guest, this.0, iid, out)
}

/// IDirect3DSurface8::GetContainer — 立体の段も同じ。
///
/// # 契約
/// - 拒む: 面でない、読めない番号、書けない出力先なら止まる
/// - 後: 段ならテクスチャ、他は装置への QueryInterface の答え @test(sake_d3d9_core::d3d8::resource::tests::a_surface_is_kept_by_its_texture_or_device)
pub fn get_container<K: Described>(state: Resourcing<'_, K>, (this, iid, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let container = match object(objects, this.0)?.kind.container() {
        Container::Level(texture) => texture,
        Container::Surface => owner(objects, this.0)?,
        Container::Other => return Err(refused(D3d8Case::NotDirect3dObject)),
    };
    identify(objects, &mut guest, container, iid, out)
}

/// IDirect3DResource8::GetDevice — 面と立体の段も同じ。
///
/// # 契約
/// - 拒む: 資源でないか、書けない出力先なら止まる
/// - 後: 参照を増やした装置を書いて D3D_OK @test(sake_d3d9_core::d3d8::resource::tests::the_device_comes_with_a_reference)
pub fn get_device<K: Described>(state: Resourcing<'_, K>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let device = owner(objects, this.0)?;
    give(objects, &mut guest, device, out)
}

/// IDirect3DResource8::GetType。
///
/// # 契約
/// - 拒む: 資源でなければ止まる
/// - 後: 資源の種類 (D3DRESOURCETYPE) @test(sake_d3d9_core::d3d8::resource::tests::only_resources_have_a_type_and_priority)
pub fn get_type<K: Described>(state: Resourcing<'_, K>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let resource = object(state.objects, this.0)?.kind.resource().ok_or_else(|| refused(D3d8Case::NotDirect3dObject))?;
    Ok(Answer::new(resource.kind))
}

/// IDirect3DResource8::PreLoad — 中身はいつも使える所にある。
///
/// # 契約
/// - 拒む: 持ち主の無い物なら止まる
/// - 後: 何も変えず 0 @test(sake_d3d9_core::d3d8::resource::tests::only_resources_have_a_type_and_priority)
pub fn pre_load<K: Described>(state: Resourcing<'_, K>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    owner(state.objects, this.0)?;
    Ok(Answer::new(0))
}

/// 資源 `this` の置き場所が MANAGED か。
///
/// # 契約
/// - 拒む: 資源でなければ止まる
/// - 後: MANAGED のテクスチャかバッファなら真 @test(sake_d3d9_core::d3d8::resource::tests::only_resources_have_a_type_and_priority)
fn managed<K: Described>(objects: &Table<K>, this: u32) -> Result<bool, Halt> {
    let resource = object(objects, this)?.kind.resource().ok_or_else(|| refused(D3d8Case::NotDirect3dObject))?;
    let pool = resource.pool.ok_or(Halt::Broken(Broken::State("段の無いテクスチャ")))?;
    Ok(pool == POOL_MANAGED)
}

/// IDirect3DResource8::SetPriority。
///
/// # 契約
/// - 拒む: 資源でなければ止まる
/// - 後: 前の度合い。MANAGED なら据え、他はいつも 0 @test(sake_d3d9_core::d3d8::resource::tests::only_resources_have_a_type_and_priority)
pub fn set_priority<K: Described>(state: Resourcing<'_, K>, (this, priority): (ComObject, Number)) -> Result<Answer, Halt> {
    if !managed(state.objects, this.0)? {
        return Ok(Answer::new(0));
    }
    let kept = &mut object_mut(state.objects, this.0)?.priority;
    Ok(Answer::new(std::mem::replace(kept, priority.0)))
}

/// IDirect3DResource8::GetPriority。
///
/// # 契約
/// - 拒む: 資源でなければ止まる
/// - 後: 据えた度合い @test(sake_d3d9_core::d3d8::resource::tests::only_resources_have_a_type_and_priority)
pub fn get_priority<K: Described>(state: Resourcing<'_, K>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    managed(state.objects, this.0)?;
    Ok(Answer::new(object(state.objects, this.0)?.priority))
}
