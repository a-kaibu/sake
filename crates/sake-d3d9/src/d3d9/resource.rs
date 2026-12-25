//! 資源に共通の方法: QueryInterface・GetDevice・GetContainer・私有のデータ・優先の度合い・PreLoad。
//!
//! 実機 (guest/d3d9own.golden): QueryInterface は IUnknown と自分のインターフェイス (テクスチャとバッファは IDirect3DResource9 も) に同じ
//! 番地を渡す。面は IDirect3DResource9 を渡さない。優先の度合いは MANAGED のテクスチャとバッファだけが覚える。

use sake::win::args::{ComObject, DataLength, Flags, Number};
use super::object::counts::{give, release_private, retain};
use super::image::{POOL_MANAGED, get_words, put_words};
use super::object::{ComKind, Kind, Private, Surface};
use super::texture::Place;
use super::{D3D_OK, D3d9, INVALIDCALL, NOTFOUND};
use sake::end::End;
use sake::guest::{Va, host_len, len32};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;
use crate::sized::sized_answer;
use sake_d3d9_core::common::{Guid, IID_UNKNOWN, NOINTERFACE, OUTOFMEMORY, PRIVATE_LIMIT};
use sake::win::state;

/// D3DSPD_IUNKNOWN。
const BY_REFERENCE: u32 = 1;
/// インターフェイスのポインタの大きさ。
const POINTER: u32 = 4;

/// IDirect3DResource9 の番号。
const IID_RESOURCE: Guid = [0x05EE_C05D, 0x4362_8F7D, 0xBAD1_99B9, 0x04C7_57F3];
/// IDirect3DBaseTexture9 の番号。
const IID_BASE_TEXTURE: Guid = [0x580C_A87E, 0x4D54_1D3C, 0xD3B7_1D99, 0xCE98_C2E3];

impl ComKind {
    /// この種類が QueryInterface で渡すインターフェイスの、IUnknown の他の番号。
    ///
    /// # 契約
    /// - 拒む: 番号を測っていない種類なら `None`
    /// - 後: 自分のインターフェイスと、親のインターフェイス @test(sake::guests d3d9own::the_default_host_matches_windows)
    const fn identities(self) -> Option<&'static [Guid]> {
        match self {
            ComKind::Factory => Some(&[[0x81BD_CBCA, 0x426D_64D4, 0x01AD_8DAE, 0x5C27_F447]]),
            ComKind::Device => Some(&[[0xD022_3B96, 0x43FD_BF7A, 0x3BA4_BD92, 0xEBB9_820D]]),
            ComKind::Surface => Some(&[[0x0CFB_AF3A, 0x429A_9FF6, 0x79A2_B399, 0x9BB8_F86A]]),
            ComKind::Texture => Some(&[[0x85C3_1227, 0x4F00_3DE5, 0x1AF1_3A9B, 0xB518_8CC3], IID_BASE_TEXTURE, IID_RESOURCE]),
            ComKind::CubeTexture => Some(&[[0xFFF3_2F81, 0x473A_D953, 0xD693_2392, 0x3FA9_AB52], IID_BASE_TEXTURE, IID_RESOURCE]),
            ComKind::VolumeTexture => Some(&[[0x2518_526C, 0x4111_E789, 0xEF47_B9A7, 0xE613_8D32], IID_BASE_TEXTURE, IID_RESOURCE]),
            ComKind::Volume => Some(&[[0x24F4_16E6, 0x4AA7_1F67, 0x3FD3_8EB8, 0xA128_316F]]),
            ComKind::VertexBuffer => Some(&[[0xB64B_B1B5, 0x4DF6_FD70, 0xD019_91BF, 0xE355_24A1], IID_RESOURCE]),
            ComKind::IndexBuffer => Some(&[[0x7C9D_D65E, 0x4529_D3F7, 0x5878_EEAC, 0x35DE_AC30], IID_RESOURCE]),
            ComKind::Declaration => Some(&[[0xDD13_C59C, 0x4098_36FA, 0xEDC7_FBA8, 0x4685_DC39]]),
            ComKind::SwapChain => Some(&[[0x7949_50F2, 0x458A_ADFC, 0xA110_5E90, 0x3B50_0B0B]]),
            ComKind::Query => Some(&[[0xD977_1460, 0x4F26_A695, 0xB827_D3BB, 0xCC41_B540]]),
            ComKind::VertexShader | ComKind::PixelShader | ComKind::Validator | ComKind::StateBlock => None,
        }
    }
}

/// オブジェクト `this` の、番号 `iid` (番地) のインターフェイスを `out` へ書く。
///
/// # 契約
/// - 拒む: オブジェクトでない、番号を測っていない種類、読めない番号、書けない出力先なら `api` の `End`
/// - 後: 持つインターフェイスなら参照を増やした同じ番地で D3D_OK、他は NULL を書いて E_NOINTERFACE @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, u32, u32) -> Result<Reply, End>)]
pub(super) fn identify(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, iid: u32, out: u32) -> Result<Reply, End> {
    let wanted: Guid = get_words(ctx, api, iid)?;
    let known = ctx.dll().kind(api, this)?.com_kind().identities().ok_or(unsupported(api, D3d9Case::NotDirect3dObject))?;
    if wanted == IID_UNKNOWN || known.contains(&wanted) {
        return give(ctx, api, this, out);
    }
    put_words(ctx, api, out, &[0])?;
    Ok(Reply::Return(NOINTERFACE))
}

/// IUnknown::QueryInterface。
///
/// # 契約
/// - 拒む: オブジェクトでない、番号を測っていない種類、読めない番号、書けない出力先なら `End`
/// - 後: [`identify`] の答え @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn query_interface(ctx: &mut Ctx<'_, '_, D3d9>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    identify(ctx, "IUnknown::QueryInterface", this.0, iid.get(), out.get())
}

/// IDirect3DSurface9::GetContainer。
///
/// # 契約
/// - 拒む: 面でない、裏の面か自動の深度の面、読めない番号、書けない出力先なら `End`
/// - 後: 段の面ならテクスチャ、作った面なら装置への QueryInterface の答え @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_container(ctx: &mut Ctx<'_, '_, D3d9>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DSurface9::GetContainer";
    let container = match ctx.dll().kind(API, this.0)? {
        Kind::Surface(Surface::Level { texture, .. }) => *texture,
        Kind::Surface(Surface::Own { device, .. }) => *device,
        Kind::Surface(Surface::Back { chain: Some(chain), .. }) => *chain,
        Kind::Surface(Surface::Back { chain: None, .. }) => return Err(unsupported(API, D3d9Case::ChainContainer)),
        Kind::Factory | Kind::Device(_) | Kind::Texture(_) | Kind::VertexBuffer(_) | Kind::IndexBuffer(_) | Kind::Declaration(_) | Kind::Shader(_) | Kind::Validator(_) | Kind::StateBlock(_) | Kind::SwapChain(_) | Kind::Query(_) | Kind::Volume(_) => return Err(unsupported(API, D3d9Case::NotSurface)),
    };
    identify(ctx, API, container, iid.get(), out.get())
}

/// 装置の持つどのオブジェクトでも同じ GetDevice。
///
/// # 契約
/// - 拒む: 装置の持つオブジェクトでないか、書けない出力先なら `End`
/// - 後: 参照を増やした装置を書いて D3D_OK @test(sake::guests d3d9own::the_default_host_matches_windows) @test(sake::guests d3d9block::the_default_host_matches_windows) @test(sake::guests d3d9make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_device(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DResource9::GetDevice";
    let device = ctx.dll().maker(API, this.0)?;
    give(ctx, API, device, out.get())
}

/// IDirect3DResource9::PreLoad — 中身はいつも使える所にある。
///
/// # 契約
/// - 拒む: 装置の持つオブジェクトでなければ `End`
/// - 後: 何も変えず 0 @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn pre_load(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll().maker("IDirect3DResource9::PreLoad", this.0)?;
    Ok(Reply::Return(0))
}

/// 資源 `this` が優先の度合いを覚えるか。
///
/// # 契約
/// - 拒む: 資源でなければ `api` の `End`
/// - 後: MANAGED のテクスチャかバッファなら真、面と他の置き場所は偽 @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn ranked(d3d: &D3d9, api: &'static str, this: u32) -> Result<bool, End> {
    match d3d.kind(api, this)? {
        Kind::Texture(texture) => Ok(texture.image(Place::FIRST).ok_or(state("段の無いテクスチャ"))?.shape.pool == POOL_MANAGED),
        Kind::VertexBuffer(buffer) | Kind::IndexBuffer(buffer) => Ok(buffer.pool == POOL_MANAGED),
        Kind::Surface(_) => Ok(false),
        Kind::Factory | Kind::Device(_) | Kind::Declaration(_) | Kind::Shader(_) | Kind::Validator(_) | Kind::StateBlock(_) | Kind::SwapChain(_) | Kind::Query(_) | Kind::Volume(_) => Err(unsupported(api, D3d9Case::NotDirect3dObject)),
    }
}

/// IDirect3DResource9::SetPriority。
///
/// # 契約
/// - 拒む: 資源でなければ `End`
/// - 後: 前の度合い。[`ranked`] の資源だけが覚え、他はいつも 0 @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Number)) -> Result<Reply, End>)]
pub(super) fn set_priority(ctx: &mut Ctx<'_, '_, D3d9>, (this, priority): (ComObject, Number)) -> Result<Reply, End> {
    const API: &str = "IDirect3DResource9::SetPriority";
    let next = if ranked(ctx.dll(), API, this.0)? { priority.0 } else { 0 };
    let kept = &mut ctx.dll_mut().object_mut(API, this.0)?.priority;
    Ok(Reply::Return(std::mem::replace(kept, next)))
}

/// IDirect3DResource9::GetPriority。
///
/// # 契約
/// - 拒む: 資源でなければ `End`
/// - 後: 覚えた度合い @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_priority(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DResource9::GetPriority";
    ranked(ctx.dll(), API, this.0)?;
    Ok(Reply::Return(ctx.dll().object(API, this.0)?.priority))
}

/// オブジェクト `this` に持たせた `key` のデータを手放す。
///
/// # 契約
/// - 拒む: オブジェクトでないか、持たせたオブジェクトを消せなければ `api` の `End`
/// - 後: 持たせてあれば真で、もう無い @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 持たせたオブジェクトを消す途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表から外すだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, &Guid) -> Result<bool, End>)]
fn forget(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, key: &Guid) -> Result<bool, End> {
    match ctx.dll_mut().object_mut(api, this)?.private.remove(key) {
        Some(given) => release_private(ctx, api, given).map(|()| true),
        None => Ok(false),
    }
}

/// IDirect3DResource9::SetPrivateData。
///
/// # 契約
/// - 拒む: オブジェクトでない、測っていない旗、大きすぎるデータ、読めない引数、Direct3D 9 のものでないインターフェイスなら `End`
/// - 後: 旗 0 ならバイトの写しを、D3DSPD_IUNKNOWN なら参照を一つ増やしたオブジェクトを持たせて D3D_OK。前に持たせたものは手放す。大きさ 0 の写しは E_OUTOFMEMORY で何も持たせず、4 でない大きさのインターフェイスは何も変えず INVALIDCALL @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前に持たせたオブジェクトを消す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(super) fn set_private_data(ctx: &mut Ctx<'_, '_, D3d9>, (this, key, data, size, flags): (ComObject, Va, Va, DataLength, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DResource9::SetPrivateData";
    ctx.dll().object(API, this.0)?;
    let key: Guid = get_words(ctx, API, key.get())?;
    let given = match (flags.0, size.0) {
        (BY_REFERENCE, POINTER) => {
            retain(ctx.dll_mut(), API, data.get())?;
            Private::Object(data.get())
        }
        (BY_REFERENCE, _) => return Ok(Reply::Return(INVALIDCALL)),
        (0, 0) => {
            forget(ctx, API, this.0, &key)?;
            return Ok(Reply::Return(OUTOFMEMORY));
        }
        (0, ..=PRIVATE_LIMIT) => Private::Bytes(abi::read_vec(ctx.process(), ctx.env(), data, host_len(size.0)).or_unsupported(API, D3d9Case::UnreadableArgs)?),
        _ => return Err(unsupported(API, D3d9Case::PrivateData)),
    };
    let before = ctx.dll_mut().object_mut(API, this.0)?.private.insert(key, given);
    if let Some(before) = before {
        release_private(ctx, API, before)?;
    }
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DResource9::GetPrivateData。
///
/// # 契約
/// - 拒む: オブジェクトでない、読めない引数、書けない出力先なら `End`
/// - 後: 値と大きさを書いて D3D_OK で、オブジェクトなら参照が一つ増える。`data` が NULL なら大きさだけを書いて D3D_OK、足りない大きさなら要る大きさを書いて D3DERR_MOREDATA、無い番号は何も書かず D3DERR_NOTFOUND @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_private_data(ctx: &mut Ctx<'_, '_, D3d9>, (this, key, data, size): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DResource9::GetPrivateData";
    let key: Guid = get_words(ctx, API, key.get())?;
    let Some(given) = ctx.dll().object(API, this.0)?.private.get(&key).cloned() else {
        return Ok(Reply::Return(NOTFOUND));
    };
    let len = match &given {
        Private::Bytes(bytes) => len32(bytes.len()).ok_or(state("私有のデータの大きさ"))?,
        Private::Object(_) => POINTER,
    };
    if let Some(answer) = sized_answer(ctx, API, (D3d9Case::UnreadableArgs, D3d9Case::UnwritableOut), (data, size), len)? {
        return Ok(answer);
    }
    match given {
        Private::Bytes(bytes) => abi::write_bytes(ctx.process(), ctx.env(), data, &bytes).or_unsupported(API, D3d9Case::UnwritableOut)?,
        Private::Object(object) => {
            give(ctx, API, object, data.get())?;
        }
    }
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DResource9::FreePrivateData。
///
/// # 契約
/// - 拒む: オブジェクトでない、読めない引数、持たせたオブジェクトを消せなければ `End`
/// - 後: 番号のデータを手放して D3D_OK。無い番号は D3DERR_NOTFOUND @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 持たせたオブジェクトを消す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn free_private_data(ctx: &mut Ctx<'_, '_, D3d9>, (this, key): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DResource9::FreePrivateData";
    let key: Guid = get_words(ctx, API, key.get())?;
    let found = forget(ctx, API, this.0, &key)?;
    Ok(Reply::Return(if found { D3D_OK } else { NOTFOUND }))
}
