//! DXGI と Direct3D 11 のオブジェクトの表: ゲストに見せたポインタ (面) から、オブジェクトと参照の数を引く。
//!
//! 実機 (guest/dxgifirst.golden・d3d11device.golden・d3d11make.golden・d3d11use.golden) の数え方:
//! - 一つのオブジェクトは幾つかの面を持つ。Direct3D 11 のオブジェクトの IUnknown と DXGI の面は、主な面と違う番地である。
//!   参照の数と付けたデータはオブジェクトに一つで、どの面から変えても同じ。
//! - 見せる参照が 0 から 1 になると持ち主の見せる参照を一つ取り、0 に戻ると返す。装置の子は装置、装置はアダプタ、アダプタは
//!   工場、鎖の裏の面は鎖を持つ。
//! - 文脈に結び付けた物は、見せる参照が 0 でも残る (内の参照)。

use sake_save::Save;
use sake::win::args::ComObject;

use kome::Resource;

use super::iid;
use sake_d3d11_core::resource::MISC_STRUCTURED;
use sake_d3d11_core::faces::{Face, Iid, Shape};
use sake_d3d11_core::lives::{self, Cleanup, Id, Object, Refused, Remains};
use sake_d3d11_core::watches::Watches;
use super::swap::Chain;
use super::vtables;
use super::{Dxgi, E_NOINTERFACE};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::dxgi::cases::DxgiCase;
use sake::win::ctx::Ctx;
use crate::d3d11::vtables as d3d11;
use crate::d3d11::store::Memory;
use crate::d3d11::{Kind as Child, device::Device};
use sake::win::error::WinError;
use sake::win::ole32::com::{Interface, S_OK};
use sake::win::state;
mod table;
mod methods;
pub(crate) use methods::*;

/// オブジェクトの種類と状態。
#[derive(Debug, Save)]
pub(crate) enum Kind {
    /// IDXGIFactory2。
    #[save(1)]
    Factory {
        /// CreateDXGIFactory1 の工場か (CreateDXGIFactory の工場は IDXGIFactory1 に答えない)。
        #[save(1)]
        first: bool,
        /// 画面の状態の知らせの登録。
        #[save(2, absent = Watches::default())]
        watches: Watches,
    },
    /// IDXGIAdapter2。
    #[save(2)]
    Adapter {
        /// 列挙の番号。
        #[save(1)]
        index: usize,
    },
    /// IDXGIOutput。
    #[save(3)]
    Output,
    /// IDXGISwapChain3。
    #[save(4)]
    SwapChain(#[save(1)] Box<Chain>),
    /// ID3D11Device3。
    #[save(5)]
    Device(#[save(1)] Box<Device>),
    /// ID3D11DeviceChild。
    #[save(6)]
    Child(#[save(1)] Child),
}

impl lives::Kind for Kind {
    fn holding(&self) -> Vec<Id> {
        match self {
            Kind::Child(child) => child.holding(),
            Kind::Factory { .. } | Kind::Adapter { .. } | Kind::Output | Kind::SwapChain(_) | Kind::Device(_) => Vec::new(),
        }
    }
}

impl Kind {
    /// QueryInterface の答えを決める形。
    ///
    /// # 契約
    /// - 後: 種類の形 @test(sake::guests d3d11device::the_default_host_matches_windows)
    const fn shape(&self, multithread: bool) -> Shape {
        match self {
            Kind::Factory { first: false, .. } => Shape::Factory,
            Kind::Factory { first: true, .. } => Shape::Factory1,
            Kind::Adapter { .. } => Shape::Adapter,
            Kind::Output => Shape::Output,
            Kind::SwapChain(_) => Shape::SwapChain,
            Kind::Device(device) => device.shape(),
            Kind::Child(child) => child.shape(multithread),
        }
    }

    /// 面 `face` の仮想関数の表。
    ///
    /// # 契約
    /// - 後: 主な面は種類の、他は面の表 @test(sake::guests d3d11device::the_default_host_matches_windows)
    const fn interface(&self, face: Face) -> &'static Interface {
        match face {
            Face::Unknown => &d3d11::IUNKNOWN,
            Face::DxgiDevice => &vtables::IDXGIDEVICE3,
            Face::DxgiResource => &vtables::IDXGIRESOURCE1,
            Face::KeyedMutex => &vtables::IDXGIKEYEDMUTEX,
            Face::DxgiSurface => &vtables::IDXGISURFACE2,
            Face::Annotation => &d3d11::ID3DUSERDEFINEDANNOTATION,
            Face::D3d10Buffer => &d3d11::ID3D10BUFFER,
            Face::D3d10Line => &d3d11::ID3D10TEXTURE1D,
            Face::D3d10Plane => &d3d11::ID3D10TEXTURE2D,
            Face::D3d10Volume => &d3d11::ID3D10TEXTURE3D,
            Face::D3d10ShaderView => &d3d11::ID3D10SHADERRESOURCEVIEW1,
            Face::D3d10TargetView => &d3d11::ID3D10RENDERTARGETVIEW,
            Face::D3d10DepthView => &d3d11::ID3D10DEPTHSTENCILVIEW,
            Face::D3d10Blend => &d3d11::ID3D10BLENDSTATE1,
            Face::D3d10Depth => &d3d11::ID3D10DEPTHSTENCILSTATE,
            Face::D3d10Raster => &d3d11::ID3D10RASTERIZERSTATE,
            Face::D3d10Sampler => &d3d11::ID3D10SAMPLERSTATE,
            Face::D3d10VertexShader => &d3d11::ID3D10VERTEXSHADER,
            Face::D3d10GeometryShader => &d3d11::ID3D10GEOMETRYSHADER,
            Face::D3d10PixelShader => &d3d11::ID3D10PIXELSHADER,
            Face::D3d10Layout => &d3d11::ID3D10INPUTLAYOUT,
            Face::D3d10Query => &d3d11::ID3D10QUERY,
            Face::Query1 => &d3d11::ID3D11QUERY1,
            Face::Device10 => &d3d11::ID3D10DEVICE1,
            Face::Multithread => &d3d11::ID3D10MULTITHREAD,
            Face::Main => match self {
                Kind::Factory { .. } => &vtables::IDXGIFACTORY2,
                Kind::Adapter { .. } => &vtables::IDXGIADAPTER2,
                Kind::Output => &vtables::IDXGIOUTPUT,
                Kind::SwapChain(_) => &vtables::IDXGISWAPCHAIN3,
                Kind::Device(_) => &d3d11::ID3D11DEVICE3,
                Kind::Child(child) => child.interface(),
            },
        }
    }
}

/// `kind` のオブジェクトを、見せる参照 1 で作り、主な面の番地を返す。
///
/// # 契約
/// - 拒む: 相手が無い、番号・参照の数・COM の区画が尽きれば `End`
/// - 後: `parents` の見せる参照と `held` の内の参照を一つずつ持つ、参照 1 のオブジェクトの主な面 @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 相手の参照を増やした後で止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Kind, Vec<Id>, Vec<Id>) -> Result<u32, End>)]
pub(crate) fn make(ctx: &mut Ctx<'_, '_, Dxgi>, kind: Kind, parents: Vec<Id>, held: Vec<Id>) -> Result<u32, End> {
    make_shown(ctx, kind, parents, held, Face::Main)
}

/// `kind` のオブジェクトを、見せる参照 1 で作り、面 `shown` の番地を返す。
///
/// # 契約
/// - 拒む: 相手が無い、番号・参照の数・COM の区画が尽きれば `End`
/// - 後: `parents` の見せる参照と `held` の内の参照を一つずつ持つ、参照 1 のオブジェクトの面 @test(sake::guests d3d10objects::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 相手の参照を増やした後で止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Kind, Vec<Id>, Vec<Id>, Face) -> Result<u32, End>)]
pub(crate) fn make_shown(ctx: &mut Ctx<'_, '_, Dxgi>, kind: Kind, parents: Vec<Id>, held: Vec<Id>, shown: Face) -> Result<u32, End> {
    let id = place(ctx.dll_mut(), kind, parents, held)?;
    ctx.dll_mut().retain(id)?;
    face(ctx, id, shown)
}

/// `kind` のオブジェクトを、見せる参照 0 で作る (内の参照だけで生きる物)。
pub(crate) fn place(dxgi: &mut Dxgi, kind: Kind, parents: Vec<Id>, held: Vec<Id>) -> Result<Id, End> {
    dxgi.objects.place(kind, parents, held).map_err(refused)
}

/// オブジェクト `id` の面 `face` の番地。まだ無ければ作る。参照の数は変えない。
///
/// # 契約
/// - 拒む: オブジェクトが無いか、COM の区画が尽きれば `End`
/// - 後: 面の番地 (同じ面は同じ番地) @test(sake::guests d3d11device::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, Face) -> Result<u32, End>)]
pub(crate) fn face(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id, face: Face) -> Result<u32, End> {
    let object = ctx.dll().object(id)?;
    if let Some(addr) = object.shown(face) {
        return Ok(addr);
    }
    let addr = ctx.com_object(object.kind.interface(face))?;
    ctx.dll_mut().objects.show(id, face, addr).map_err(refused)?;
    Ok(addr)
}

/// 見せる参照を一つ手放し、残る数を返す。0 になれば持ち主の見せる参照を返し、内の参照も無ければ消す。
///
/// # 契約
/// - 拒む: オブジェクトが無いか、面を返せなければ `End`
/// - 後: 残る数。見せる参照の無くなった装置は、結び付けた物とともに消える @test(sake::guests d3d11use::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id) -> Result<u32, End>)]
pub(crate) fn release(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id) -> Result<u32, End> {
    let (left, gone) = ctx.dll_mut().objects.release(id).map_err(refused)?;
    clean(ctx, gone)?;
    Ok(left)
}

/// 内の参照を一つ手放す。どちらの参照も無ければ消す。
///
/// # 契約
/// - 拒む: オブジェクトが無いか、内の参照が無いか、面を返せなければ `End`
/// - 後: 内の参照が一つ減り、最後なら消える @test(sake::guests d3d11use::the_default_host_matches_windows)
pub(crate) fn let_go(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id) -> Result<(), End> {
    let gone = ctx.dll_mut().objects.let_go(id).map_err(refused)?;
    clean(ctx, gone)
}

/// 鎖 `id` の裏の面を `new` に替え、前の面を手放す。
///
/// # 契約
/// - 拒む: どちらかのオブジェクトが無いか、数があふれるか、面を返せなければ `End`
/// - 後: 内に持つ物は `new` だけ @test(sake::guests d3d11swap::the_default_host_matches_windows)
pub(super) fn exchange(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id, new: Id) -> Result<(), End> {
    let gone = ctx.dll_mut().objects.exchange(id, new).map_err(refused)?;
    clean(ctx, gone)
}

/// 数えられない訳を、止まる訳にする。
pub(super) const fn refused(why: Refused) -> End {
    match why {
        Refused::Full => End::Limit(Resource::Objects),
        Refused::Missing => state("DXGI のオブジェクトが無い"),
        Refused::NotHeld => state("内の参照が無いオブジェクトを手放す"),
    }
}

/// 消えたオブジェクトの残したものを、順に片付ける。
///
/// # 契約
/// - 拒む: 区画か確保を返せないか、消えた鎖の裏の面を見る見え方が文脈に残れば `End`
/// - 後: 面の区画と、画面へ出す面のゲストの確保を返し、付いていたゲストのオブジェクトを手放す並びに足す。鎖が消えれば最後のエラーは ERROR_FILE_NOT_FOUND @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
fn clean(ctx: &mut Ctx<'_, '_, Dxgi>, gone: Cleanup<Kind>) -> Result<(), End> {
    for remains in gone.into_order() {
        match remains {
            Remains::Faces(faces) => for addr in faces {
                ctx.free_com_object(addr)?;
            },
            Remains::Gone { kind, guests, outlived } => {
                match kind {
                    Kind::SwapChain(_) if outlived => return Err(unsupported("IDXGISwapChain::Release", DxgiCase::ChainBufferBound)),
                    Kind::SwapChain(_) => ctx.set_last_error(WinError::FILE_NOT_FOUND)?,
                    Kind::Child(Child::Resource(resource)) => if let Memory::Guest(base) = resource.memory {
                        ctx.free_pages(base)?;
                    },
                    Kind::Child(Child::Deferred(deferred)) => for mapped in deferred.maps {
                        ctx.free_pages(mapped.memory)?;
                    },
                    Kind::Child(Child::Context(_) | Child::View(_) | Child::State(_) | Child::Query(_) | Child::Shader(_) | Child::Layout(_) | Child::List(_) | Child::Linkage(_) | Child::Instance(..) | Child::ContextState(_) | Child::Opened(_)) | Kind::Factory { .. } | Kind::Adapter { .. } | Kind::Output | Kind::Device(_) => {}
                }
                ctx.dll_mut().farewells.extend(guests);
            }
        }
    }
    Ok(())
}

/// オブジェクト `id` の、`iid` に答える面を `out` へ書き、参照を一つ増やす。
///
/// # 契約
/// - 拒む: 測っていない IID、書けない出力先なら `End`
/// - 後: 答えれば S_OK で面の番地、答えなければ E_NOINTERFACE で NULL を書く @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, (Va, Va)) -> Result<Reply, End>)]
pub(crate) fn hand_out(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, id: Id, (iid, out): (Va, Va)) -> Result<Reply, End> {
    let name = read_iid(ctx, api, iid.get())?;
    let shape = ctx.dll().shape(id)?;
    if name.is_some_and(|name| shape.unported(name)) {
        return Err(unsupported(api, DxgiCase::Direct3d10Interface));
    }
    let answered = if name == Some(Iid::DxgiKeyedMutex) { ctx.dll().keyed(id).then_some(Face::KeyedMutex) } else { name.and_then(|name| shape.answer(name)) };
    let addr = match answered {
        Some(answered) => {
            ctx.dll_mut().retain(id)?;
            face(ctx, id, answered)?
        }
        None => 0,
    };
    put(ctx, api, out.get(), &addr.to_le_bytes())?;
    Ok(Reply::Return(if addr == 0 { E_NOINTERFACE } else { S_OK }))
}

/// ゲストの `addr` へ `bytes` を書く。
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32, &[u8]) -> Result<(), End>)]
pub(crate) fn put(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, addr: u32, bytes: &[u8]) -> Result<(), End> {
    use sake::win::abi::{self, Guest};
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(addr), bytes).or_unsupported(api, DxgiCase::BadPointer)
}

/// ゲストの `out` から語 `words` を並べて書く。
///
/// # 契約
/// - 拒む: 書けない番地なら `End`
/// - 後: 小さい端が先の 4 バイトずつの並び @test(sake::guests d3d11make::the_default_host_matches_windows)
#[flux_rs::spec(fn<I>(&mut Ctx<Dxgi>, &str, Va, I) -> Result<(), End>)]
pub(crate) fn put_words<I: IntoIterator<Item = u32>>(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, out: Va, words: I) -> Result<(), End> {
    let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    put(ctx, api, out.get(), &bytes)
}
