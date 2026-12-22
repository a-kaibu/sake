//! 資源に共通の方法: QueryInterface、GetDevice、GetContainer、私有のデータ、優先の度合い。
//!
//! 実機 (guest/d3d8init.golden・d3d8lock.golden): QueryInterface は自分のインターフェイスと IUnknown (テクスチャとバッファは
//! IDirect3DResource8 も) に同じ番地を渡す。面と立体の段は IDirect3DResource8 を持たない。

use super::image::{POOL_MANAGED, get_words, put_words};
use super::object::{Guid, Kind, retain};
use super::texture::Layout;
use super::{D3D_OK, D3d8, NOTFOUND};
use crate::end::End;
use crate::guest::{Va, host_len, len32};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::D3d8Case;
use crate::win::ctx::Ctx;
use crate::win::state;

/// E_NOINTERFACE。
const NOINTERFACE: u32 = 0x8000_4002;
/// E_OUTOFMEMORY。
const OUTOFMEMORY: u32 = 0x8007_000E;
/// D3DERR_MOREDATA。
const MOREDATA: u32 = 0x8876_0867;
/// 測った私有のデータの旗 (値の写し)。
const BY_VALUE: u32 = 0;
/// 私有のデータの大きさの限り。ゲストのメモリを読む前に確かめる。
const PRIVATE_LIMIT: u32 = 0x0100_0000;

/// IUnknown の番号。
const IID_UNKNOWN: Guid = [0x0000_0000, 0x0000_0000, 0x0000_00C0, 0x4600_0000];
/// IDirect3DResource8 の番号。
const IID_RESOURCE: Guid = [0x1B36_BB7B, 0x410A_09B7, 0x147D_45B4, 0x3FB3_D730];
/// IDirect3DBaseTexture8 の番号。
const IID_BASE_TEXTURE: Guid = [0xB421_1CFA, 0x4A9F_51B9, 0x99DB_78AB, 0x8E67_BBB2];

impl Kind {
    /// この種類が QueryInterface で渡すインターフェイスの、IUnknown の他の番号。
    ///
    /// # 契約
    /// - 後: 自分のインターフェイスと、親のインターフェイス @test(sake::guests d3d8caps::the_default_host_matches_windows) @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows) @kani(d3d8_kind_identities)
    #[flux_rs::spec(fn(&Self) -> &[Guid])]
    pub(super) const fn identities(&self) -> &'static [Guid] {
        match self {
            Kind::Factory => &[[0x1DD9_E8DA, 0x4D40_1C77, 0xFE98_CFB0, 0x1295_FFFD]],
            Kind::Device(_) => &[[0x7385_E5DF, 0x41D5_8FE8, 0xB4D7_B686, 0xCFB6_4785]],
            Kind::Chain(_) => &[[0x928C_088B, 0x4C6B_76B9, 0x90A5_36A5, 0xCD76_3885]],
            Kind::Surface(_) | Kind::Level(_) => &[[0xB96E_EBCA, 0x4EA5_B326, 0xF52F_2F88, 0xDD21_E0BA]],
            Kind::Volume(_) => &[[0xBD73_49F5, 0x42E4_14F1, 0x2397_799C, 0xC040_DB80]],
            Kind::Vertices(_) => &[[0x8AEE_EAC7, 0x44D4_05F9, 0x0B00_91B5, 0x95CB_F10D], IID_RESOURCE],
            Kind::Indices(_) => &[[0x0E68_9C9A, 0x44A0_053D, 0x0EDB_929D, 0x860F_753D], IID_RESOURCE],
            Kind::Texture(texture) => match texture.layout {
                Layout::Flat => &[[0xE4CD_D575, 0x4F01_2866, 0xEC7E_2EB1, 0x5893_ECE1], IID_BASE_TEXTURE, IID_RESOURCE],
                Layout::Cube => &[[0x3EE5_B968, 0x4C34_2ACA, 0x0C7E_B58B, 0x50B7_193D], IID_BASE_TEXTURE, IID_RESOURCE],
                Layout::Volume => &[[0x4B8A_AAFA, 0x42BA_140F, 0x7E59_3191, 0xAD2E_AAAF], IID_BASE_TEXTURE, IID_RESOURCE],
            },
        }
    }
}

/// オブジェクト `object` の参照を増やして、番地を `out` へ書く。
///
/// # 契約
/// - 拒む: オブジェクトでないか、書けなければ `api` の `End`
/// - 後: 参照が一つ増え、番地を書いて D3D_OK @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, u32) -> Result<Reply, End>)]
pub(super) fn give(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, object: u32, out: u32) -> Result<Reply, End> {
    retain(ctx.dll_mut(), api, object)?;
    put_words(ctx, api, out, &[object])?;
    Ok(Reply::Return(D3D_OK))
}

/// オブジェクト `this` の、番号 `iid` (番地) のインターフェイスを `out` へ書く。
///
/// # 契約
/// - 拒む: オブジェクトでない、読めない番号、書けない出力先なら `api` の `End`
/// - 後: 持つインターフェイスなら参照を増やした同じ番地で D3D_OK、他は NULL を書いて E_NOINTERFACE @test(sake::guests d3d8caps::the_default_host_matches_windows) @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, u32, u32) -> Result<Reply, End>)]
fn identify(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, iid: u32, out: u32) -> Result<Reply, End> {
    let wanted: Guid = get_words(ctx, api, iid)?;
    if wanted == IID_UNKNOWN || ctx.dll().object(api, this)?.kind.identities().contains(&wanted) {
        return give(ctx, api, this, out);
    }
    put_words(ctx, api, out, &[0])?;
    Ok(Reply::Return(NOINTERFACE))
}

/// IUnknown::QueryInterface。
///
/// # 契約
/// - 拒む: オブジェクトでない、読めない番号、書けない出力先なら `End`
/// - 後: [`identify`] の答え @test(sake::guests d3d8caps::the_default_host_matches_windows) @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn query_interface(ctx: &mut Ctx<'_, '_, D3d8>, (this, iid, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IUnknown::QueryInterface";
    identify(ctx, API, this, iid, out)
}

/// IDirect3DSurface8::GetContainer — 立体の段も同じ。
///
/// # 契約
/// - 拒む: 面でない、読めない番号、書けない出力先なら `End`
/// - 後: 段ならテクスチャ、他は装置への QueryInterface の答え @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_container(ctx: &mut Ctx<'_, '_, D3d8>, (this, iid, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DSurface8::GetContainer";
    ctx.dll().image(API, this)?;
    let container = match ctx.dll().level(this) {
        Some(level) => level.texture,
        None => ctx.dll().owner(API, this)?,
    };
    identify(ctx, API, container, iid, out)
}

/// IDirect3DResource8::GetDevice — 面と立体の段も同じ。
///
/// # 契約
/// - 拒む: 資源でないか、書けない出力先なら `End`
/// - 後: 参照を増やした装置を書いて D3D_OK @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_device(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DResource8::GetDevice";
    let device = ctx.dll().owner(API, this)?;
    give(ctx, API, device, out)
}

/// IDirect3DResource8::GetType。
///
/// # 契約
/// - 拒む: 資源でなければ `End`
/// - 後: 資源の種類 (D3DRESOURCETYPE): 平らなテクスチャ 3、立体 4、立方体 5、頂点バッファ 6、番号のバッファ 7 @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_type(ctx: &mut Ctx<'_, '_, D3d8>, (this,): (u32,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DResource8::GetType";
    match ctx.dll().object(API, this)?.kind {
        Kind::Texture(ref texture) => Ok(Reply::Return(texture.layout.resource())),
        Kind::Vertices(_) => Ok(Reply::Return(6)),
        Kind::Indices(_) => Ok(Reply::Return(7)),
        Kind::Factory | Kind::Device(_) | Kind::Chain(_) | Kind::Surface(_) | Kind::Level(_) | Kind::Volume(_) => Err(unsupported(API, D3d8Case::NotDirect3dObject)),
    }
}

/// IDirect3DResource8::PreLoad — 中身はいつも使える所にある。
///
/// # 契約
/// - 拒む: 資源でなければ `End`
/// - 後: 何も変えず 0 @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32,)) -> Result<Reply, End>)]
pub(super) fn pre_load(ctx: &mut Ctx<'_, '_, D3d8>, (this,): (u32,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DResource8::PreLoad";
    ctx.dll().owner(API, this)?;
    Ok(Reply::Return(0))
}

/// 資源 `this` の置き場所が MANAGED か。
///
/// # 契約
/// - 拒む: 資源でなければ `api` の `End`
/// - 後: MANAGED のテクスチャかバッファなら真 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&D3d8, &str, u32) -> Result<bool, End>)]
fn managed(d3d: &D3d8, api: &'static str, this: u32) -> Result<bool, End> {
    match &d3d.object(api, this)?.kind {
        Kind::Texture(texture) => Ok(texture.first().ok_or(state("段の無いテクスチャ"))?.pool == POOL_MANAGED),
        Kind::Vertices(buffer) | Kind::Indices(buffer) => Ok(buffer.pool == POOL_MANAGED),
        Kind::Factory | Kind::Device(_) | Kind::Chain(_) | Kind::Surface(_) | Kind::Level(_) | Kind::Volume(_) => Err(unsupported(api, D3d8Case::NotDirect3dObject)),
    }
}

/// IDirect3DResource8::SetPriority。
///
/// # 契約
/// - 拒む: 資源でなければ `End`
/// - 後: 前の度合い。MANAGED なら据え、他はいつも 0 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_priority(ctx: &mut Ctx<'_, '_, D3d8>, (this, priority): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DResource8::SetPriority";
    if !managed(ctx.dll(), API, this)? {
        return Ok(Reply::Return(0));
    }
    let kept = &mut ctx.dll_mut().object_mut(API, this)?.priority;
    Ok(Reply::Return(std::mem::replace(kept, priority)))
}

/// IDirect3DResource8::GetPriority。
///
/// # 契約
/// - 拒む: 資源でなければ `End`
/// - 後: 据えた度合い @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_priority(ctx: &mut Ctx<'_, '_, D3d8>, (this,): (u32,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DResource8::GetPriority";
    managed(ctx.dll(), API, this)?;
    Ok(Reply::Return(ctx.dll().object(API, this)?.priority))
}

/// IDirect3DResource8::SetPrivateData — 面と立体の段も同じ。
///
/// # 契約
/// - 拒む: オブジェクトでない、インターフェイスを持たせる旗、読めない引数なら `End`
/// - 後: 番号の値を写して D3D_OK。大きさ 0 は空の値にして E_OUTOFMEMORY @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_private_data(ctx: &mut Ctx<'_, '_, D3d8>, (this, key, data, size, flags): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DResource8::SetPrivateData";
    ctx.dll().object(API, this)?;
    if flags != BY_VALUE || size > PRIVATE_LIMIT {
        return Err(unsupported(API, D3d8Case::PrivateObject));
    }
    let key: Guid = get_words(ctx, API, key)?;
    let bytes = abi::read_vec(ctx.process(), ctx.env(), Va::new(data), host_len(size)).or_unsupported(API, D3d8Case::UnreadableArgs)?;
    ctx.dll_mut().object_mut(API, this)?.private.insert(key, bytes);
    Ok(Reply::Return(if size == 0 { OUTOFMEMORY } else { D3D_OK }))
}

/// IDirect3DResource8::GetPrivateData — 面と立体の段も同じ。
///
/// # 契約
/// - 拒む: オブジェクトでない、読めない引数、書けない出力先なら `End`
/// - 後: 値と大きさを書いて D3D_OK。`data` が NULL なら大きさだけを書いて D3D_OK、足りない大きさなら要る大きさを書いて D3DERR_MOREDATA、無い番号は何も書かず D3DERR_NOTFOUND @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_private_data(ctx: &mut Ctx<'_, '_, D3d8>, (this, key, data, size): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DResource8::GetPrivateData";
    let key: Guid = get_words(ctx, API, key)?;
    let Some(bytes) = ctx.dll().object(API, this)?.private.get(&key).cloned() else {
        return Ok(Reply::Return(NOTFOUND));
    };
    let [room] = get_words(ctx, API, size)?;
    let len = len32(bytes.len()).ok_or(state("私有のデータの大きさ"))?;
    put_words(ctx, API, size, &[len])?;
    if data == 0 {
        return Ok(Reply::Return(D3D_OK));
    }
    if room < len {
        return Ok(Reply::Return(MOREDATA));
    }
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(data), &bytes).or_unsupported(API, D3d8Case::UnwritableOut)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DResource8::FreePrivateData — 面と立体の段も同じ。
///
/// # 契約
/// - 拒む: オブジェクトでないか、読めない引数なら `End`
/// - 後: 番号の値を消して D3D_OK。無い番号は D3DERR_NOTFOUND @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を空ける途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn free_private_data(ctx: &mut Ctx<'_, '_, D3d8>, (this, key): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DResource8::FreePrivateData";
    let key: Guid = get_words(ctx, API, key)?;
    let found = ctx.dll_mut().object_mut(API, this)?.private.remove(&key).is_some();
    Ok(Reply::Return(if found { D3D_OK } else { NOTFOUND }))
}
