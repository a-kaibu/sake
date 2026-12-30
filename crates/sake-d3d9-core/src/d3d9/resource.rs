//! 資源に共通の方法: AddRef・Release・QueryInterface・GetDevice・GetContainer・優先の度合い・PreLoad。私有のデータは [`private`]。
//!
//! 実機 (guest/d3d9own.golden): QueryInterface は IUnknown と自分のインターフェイス (テクスチャとバッファは IDirect3DResource9 も) に同じ
//! 番地を渡す。面は IDirect3DResource9 を渡さない。優先の度合いは MANAGED のテクスチャとバッファだけが覚える。

use sake_core::end::Broken;
use sake_winapi::args::{ComObject, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::calling::{Calling, kind, read_words, refused, stopped, write_words};
use super::cases::D3d9Case;
use super::image::POOL_MANAGED;
use super::object::{Kind, Private, Surface};
use super::texture::Place;
use crate::common::lives::{Cleanup, keeper, release, retain};
use crate::common::reclaim::Reclaiming;
use crate::common::table::Table;
use crate::common::{D3D_OK, IID_UNKNOWN, NOINTERFACE};

pub mod private;
#[cfg(test)]
mod tests;

/// どのインターフェイスでも同じ AddRef — 増やした後の参照の数を返す。
///
/// # 契約
/// - 拒む: Direct3D 9 のオブジェクトでなければ止まる。参照の数があふれれば `Exhausted`
/// - 後: 参照を一つ増やした後の数 @test(tests::references_come_and_go)
/// - 失敗: 変えうる objects — 装置の参照を増やした後で面の参照があふれる
pub fn add_ref(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(retain(state.objects, this.0).map_err(stopped)?))
}

/// どのインターフェイスでも同じ Release の、答えと返すもの。
pub struct LetGo;

impl Reclaiming for LetGo {
    type Args = (ComObject,);
    type State<'a> = Calling<'a>;

    /// IUnknown::Release。
    ///
    /// # 契約
    /// - 拒む: Direct3D 9 のオブジェクトでないか、DC を取ったままの面が消えるなら止まる
    /// - 後: 参照を一つ減らした後の数と、消えた物の返すもの。装置の持つ面は残る @test(tests::references_come_and_go)
    /// - 失敗: 変えうる objects — 幾つかを消した後で止まる
    fn run(state: Calling<'_>, (this,): (ComObject,)) -> Result<(u32, Cleanup<Va>), Halt> {
        release(state.objects, this.0).map_err(stopped)
    }
}

/// オブジェクト `object` の参照を増やして、番地を `out` へ書く。
///
/// # 契約
/// - 拒む: オブジェクトでないか、書けなければ止まる
/// - 後: 参照が一つ増え、番地を書いて D3D_OK @test(tests::the_device_comes_with_a_reference)
/// - 失敗: 変えうる objects — 参照を増やした後で書けずに止まる
fn give(objects: &mut Table<Kind, Private>, guest: &mut Guest<'_>, object: u32, out: Va) -> Result<Answer, Halt> {
    retain(objects, object).map_err(stopped)?;
    write_words(guest, out, &[object])?;
    Ok(Answer::new(D3D_OK))
}

/// オブジェクト `this` の、番号 `iid` (番地) のインターフェイスを `out` へ書く。
///
/// # 契約
/// - 拒む: オブジェクトでない、番号を測っていない種類、読めない番号、書けない出力先なら止まる
/// - 後: 持つインターフェイスなら参照を増やした同じ番地で D3D_OK、他は NULL を書いて E_NOINTERFACE @test(tests::only_known_interfaces_are_given)
/// - 失敗: 変えうる objects — 参照を増やした後で書けずに止まる
fn identify(objects: &mut Table<Kind, Private>, guest: &mut Guest<'_>, this: u32, iid: Va, out: Va) -> Result<Answer, Halt> {
    let wanted = read_words(guest, iid)?;
    let known = kind(objects, this)?.com_kind().identities().ok_or_else(|| refused(D3d9Case::NotDirect3dObject))?;
    if wanted == IID_UNKNOWN || known.contains(&wanted) {
        return give(objects, guest, this, out);
    }
    write_words(guest, out, &[0])?;
    Ok(Answer::new(NOINTERFACE))
}

/// IUnknown::QueryInterface。
///
/// # 契約
/// - 拒む: [`identify`] の拒むものなら止まる
/// - 後: [`identify`] の答え @test(tests::only_known_interfaces_are_given)
/// - 失敗: 変えうる objects — 参照を増やした後で書けずに止まる
pub fn query_interface(state: Calling<'_>, (this, iid, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    identify(objects, &mut guest, this.0, iid, out)
}

/// IDirect3DSurface9::GetContainer。
///
/// # 契約
/// - 拒む: 面でない、裏の面か自動の深度の面、読めない番号、書けない出力先なら止まる
/// - 後: 段の面ならテクスチャ、作った面なら装置への QueryInterface の答え @test(tests::a_surface_is_kept_by_its_texture_or_device)
/// - 失敗: 変えうる objects — 参照を増やした後で書けずに止まる
pub fn get_container(state: Calling<'_>, (this, iid, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let container = match kind(objects, this.0)? {
        Kind::Surface(Surface::Level { texture, .. }) => *texture,
        Kind::Surface(Surface::Own { device, .. }) => *device,
        Kind::Surface(Surface::Back { chain: Some(chain), .. }) => *chain,
        Kind::Surface(Surface::Back { chain: None, .. }) => return Err(refused(D3d9Case::ChainContainer)),
        Kind::Factory | Kind::Device(_) | Kind::Texture(_) | Kind::VertexBuffer(_) | Kind::IndexBuffer(_) | Kind::Declaration(_) | Kind::Shader(_) | Kind::Validator(_) | Kind::StateBlock(_) | Kind::SwapChain(_) | Kind::Query(_) | Kind::Volume(_) => return Err(refused(D3d9Case::NotSurface)),
    };
    identify(objects, &mut guest, container, iid, out)
}

/// IDirect3DVolume9::GetContainer。
///
/// # 契約
/// - 拒む: 立体の段でない、読めない番号、書けない出力先なら止まる
/// - 後: テクスチャへの QueryInterface の答え @test(tests::a_surface_is_kept_by_its_texture_or_device)
/// - 失敗: 変えうる objects — 参照を増やした後で書けずに止まる
pub fn get_volume_container(state: Calling<'_>, (this, iid, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let Kind::Volume(volume) = kind(objects, this.0)? else {
        return Err(refused(D3d9Case::NotTexture));
    };
    let texture = volume.texture;
    identify(objects, &mut guest, texture, iid, out)
}

/// 資源 `this` を作った装置。段の面はテクスチャの装置。
///
/// # 契約
/// - 拒む: 装置か、装置の持たないオブジェクトなら止まる
/// - 後: 持ち主の装置 @test(tests::the_device_comes_with_a_reference)
fn maker(objects: &Table<Kind, Private>, this: u32) -> Result<u32, Halt> {
    match kind(objects, keeper(objects, this))? {
        Kind::Device(_) => Err(refused(D3d9Case::NotDirect3dObject)),
        kind @ (Kind::Factory | Kind::Surface(_) | Kind::Texture(_) | Kind::VertexBuffer(_) | Kind::IndexBuffer(_) | Kind::Declaration(_) | Kind::Shader(_) | Kind::Validator(_) | Kind::StateBlock(_) | Kind::SwapChain(_) | Kind::Query(_) | Kind::Volume(_)) => kind.owner().ok_or_else(|| refused(D3d9Case::NotDirect3dObject)),
    }
}

/// 装置の持つどのオブジェクトでも同じ GetDevice。
///
/// # 契約
/// - 拒む: 装置の持つオブジェクトでないか、書けない出力先なら止まる
/// - 後: 参照を増やした装置を書いて D3D_OK @test(tests::the_device_comes_with_a_reference)
/// - 失敗: 変えうる objects — 参照を増やした後で書けずに止まる
pub fn get_device(state: Calling<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let device = maker(objects, this.0)?;
    give(objects, &mut guest, device, out)
}

/// IDirect3DResource9::PreLoad — 中身はいつも使える所にある。
///
/// # 契約
/// - 拒む: 装置の持つオブジェクトでなければ止まる
/// - 後: 何も変えず 0 @test(tests::the_device_comes_with_a_reference)
pub fn pre_load(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    maker(state.objects, this.0)?;
    Ok(Answer::new(0))
}

/// 資源 `this` が優先の度合いを覚えるか。
///
/// # 契約
/// - 拒む: 資源でなければ止まる
/// - 後: MANAGED のテクスチャかバッファなら真、面と他の置き場所は偽 @test(tests::only_managed_resources_keep_a_priority)
fn ranked(objects: &Table<Kind, Private>, this: u32) -> Result<bool, Halt> {
    match kind(objects, this)? {
        Kind::Texture(texture) => {
            let image = texture.image(Place::FIRST).ok_or(Halt::Broken(Broken::State("段の無いテクスチャ")))?;
            Ok(image.shape.pool == POOL_MANAGED)
        }
        Kind::VertexBuffer(buffer) | Kind::IndexBuffer(buffer) => Ok(buffer.pool == POOL_MANAGED),
        Kind::Surface(_) => Ok(false),
        Kind::Factory | Kind::Device(_) | Kind::Declaration(_) | Kind::Shader(_) | Kind::Validator(_) | Kind::StateBlock(_) | Kind::SwapChain(_) | Kind::Query(_) | Kind::Volume(_) => Err(refused(D3d9Case::NotDirect3dObject)),
    }
}

/// IDirect3DResource9::SetPriority。
///
/// # 契約
/// - 拒む: 資源でなければ止まる
/// - 後: 前の度合い。[`ranked`] の資源だけが覚え、他はいつも 0 @test(tests::only_managed_resources_keep_a_priority)
pub fn set_priority(state: Calling<'_>, (this, priority): (ComObject, Number)) -> Result<Answer, Halt> {
    let next = if ranked(state.objects, this.0)? { priority.0 } else { 0 };
    let object = state.objects.get_mut(&this.0).ok_or_else(|| refused(D3d9Case::NotDirect3dObject))?;
    Ok(Answer::new(std::mem::replace(&mut object.priority, next)))
}

/// IDirect3DResource9::GetPriority。
///
/// # 契約
/// - 拒む: 資源でなければ止まる
/// - 後: 覚えた度合い @test(tests::only_managed_resources_keep_a_priority)
pub fn get_priority(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    ranked(state.objects, this.0)?;
    let object = state.objects.get(&this.0).ok_or_else(|| refused(D3d9Case::NotDirect3dObject))?;
    Ok(Answer::new(object.priority))
}
