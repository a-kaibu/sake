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

impl Dxgi {
    /// 面 `this` のオブジェクトの番号。
    pub(crate) fn id(&self, api: &'static str, this: u32) -> Result<Id, End> {
        self.objects.id(this).ok_or(unsupported(api, DxgiCase::NotObject))
    }

    /// 番号 `id` のオブジェクト。
    pub(crate) fn object(&self, id: Id) -> Result<&Object<Kind>, End> {
        self.objects.get(id).ok_or(state("DXGI のオブジェクトが無い"))
    }

    /// [`Dxgi::object`] の書き換えられる形。
    pub(crate) fn object_mut(&mut self, id: Id) -> Result<&mut Object<Kind>, End> {
        self.objects.get_mut(id).ok_or(state("DXGI のオブジェクトが無い"))
    }

    /// `pick` の選ぶ、番号の一番小さいオブジェクト。
    pub(crate) fn find(&self, pick: impl Fn(&Object<Kind>) -> bool) -> Option<Id> {
        self.objects.find(pick)
    }

    /// 面 `this` の装置の番号と状態。
    pub(crate) fn device(&self, api: &'static str, this: u32) -> Result<(Id, &Device), End> {
        let id = self.id(api, this)?;
        let Kind::Device(device) = &self.object(id)?.kind else {
            return Err(unsupported(api, DxgiCase::NotDevice));
        };
        Ok((id, device))
    }

    /// 装置 `id` の書き換えられる状態。
    ///
    /// # 契約
    /// - 拒む: 装置でなければ `End`
    /// - 後: 装置 (自らは変えない) @test(sake::guests d3d10mt::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    pub(crate) fn device_at_mut(&mut self, id: Id) -> Result<&mut Device, End> {
        let Kind::Device(device) = &mut self.object_mut(id)?.kind else {
            return Err(state("装置の番号の相手が装置でない"));
        };
        Ok(device)
    }

    /// 面 `this` の装置の書き換えられる状態。
    ///
    /// # 契約
    /// - 拒む: 装置の面でなければ `End`
    /// - 後: 装置 (自らは変えない)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Device, End>)]
    pub(crate) fn device_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Device, End> {
        let id = self.id(api, this)?;
        let Kind::Device(device) = &mut self.object_mut(id)?.kind else {
            return Err(unsupported(api, DxgiCase::NotDevice));
        };
        Ok(device)
    }

    /// 面 `this` のアダプタの番号と、列挙の番号。
    pub(crate) fn adapter(&self, api: &'static str, this: u32) -> Result<(Id, usize), End> {
        let id = self.id(api, this)?;
        let Kind::Adapter { index } = self.object(id)?.kind else {
            return Err(unsupported(api, DxgiCase::NotAdapter));
        };
        Ok((id, index))
    }

    /// オブジェクト `id` の QueryInterface の形。
    ///
    /// # 契約
    /// - 拒む: オブジェクトが無ければ `End`
    /// - 後: 装置の子は、装置が SINGLETHREADED でなければ multithread @test(sake::guests d3d10make::the_default_host_matches_windows)
    pub(crate) fn shape(&self, id: Id) -> Result<Shape, End> {
        let kind = &self.object(id)?.kind;
        if let Kind::Child(Child::View(view)) = kind {
            let structured = self.resource_of(view.resource)?.misc & MISC_STRUCTURED != 0;
            return Ok(Shape::View(view.role, view.legacy(structured)));
        }
        // 装置は、状態の物を作るか D3D10 の装置として作ると、D3D10 の面に答える (guest/d3d11ctxten.golden)。
        if let Kind::Device(device) = kind {
            return Ok(Shape::Device { ten: self.answers_ten(id)?, multithread: device.multithread() });
        }
        let guarded = matches!(kind, Kind::Child(_)) && {
            let device = self.device_of(id)?;
            matches!(&self.object(device)?.kind, Kind::Device(device) if device.multithread())
        };
        Ok(kind.shape(guarded))
    }

    /// 装置が生きている間ずっと持つ、最初の相手 (直ちの文脈)。
    pub(crate) fn kept(&self, id: Id) -> Result<Id, End> {
        self.object(id)?.held().first().copied().ok_or(state("装置の直ちの文脈が無い"))
    }

    /// オブジェクト `id` に、生きている間 `other` の内の参照を一つ持たせる。
    pub(crate) fn keep(&mut self, id: Id, other: Id) -> Result<(), End> {
        self.objects.keep(id, other).map_err(refused)
    }

    /// 見せる参照を持つ最初の相手。
    pub(crate) fn parent(&self, id: Id) -> Result<Id, End> {
        self.object(id)?.parents().first().copied().ok_or(state("DXGI のオブジェクトの持ち主が無い"))
    }

    /// オブジェクト `id` の装置 (持ち主をたどる)。
    ///
    /// # 契約
    /// - 拒む: 装置に着かなければ内部の不変条件の違反
    /// - 後: 装置の子と鎖は作った装置、鎖の裏の面は鎖の装置 @test(sake::guests d3d11swap::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    pub(crate) fn device_of(&self, id: Id) -> Result<Id, End> {
        self.objects.above(id, |kind| matches!(kind, Kind::Device(_))).ok_or(state("DXGI のオブジェクトの持ち主に装置が無い"))
    }

    /// 見せる参照を一つ増やし、増やした後の数を返す。0 からなら持ち主の見せる参照も増やす。
    ///
    /// # 契約
    /// - 拒む: オブジェクトが無いか、数があふれれば `End`
    /// - 後: 増やした後の数 @test(sake::guests d3d11use::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 持ち主の数を増やした後であふれる
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, Id) -> Result<u32, End>)]
    pub(crate) fn retain(&mut self, id: Id) -> Result<u32, End> {
        self.objects.retain(id).map_err(refused)
    }

    /// 内の参照を一つ増やす。
    pub(crate) fn hold(&mut self, id: Id) -> Result<(), End> {
        self.objects.hold(id).map_err(refused)
    }
}

/// `kind` のオブジェクトを、見せる参照 1 で作り、主な面の番地を返す。
///
/// # 契約
/// - 拒む: 相手が無い、番号・参照の数・COM の区画が尽きれば `End`
/// - 後: `parents` の見せる参照と `held` の内の参照を一つずつ持つ、参照 1 のオブジェクトの主な面 @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 相手の参照を増やした後で止まる
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Kind, Vec<Id>, Vec<Id>) -> Result<u32, End>)]
pub(crate) fn make(ctx: &mut Ctx<'_, '_, Dxgi>, kind: Kind, parents: Vec<Id>, held: Vec<Id>) -> Result<u32, End> {
    make_shown(ctx, kind, parents, held, Face::Main)
}

/// `kind` のオブジェクトを、見せる参照 1 で作り、面 `shown` の番地を返す。
///
/// # 契約
/// - 拒む: 相手が無い、番号・参照の数・COM の区画が尽きれば `End`
/// - 後: `parents` の見せる参照と `held` の内の参照を一つずつ持つ、参照 1 のオブジェクトの面 @test(sake::guests d3d10objects::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 相手の参照を増やした後で止まる
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを外した後で区画を返す途中で止まる
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを外した後で区画を返す途中で止まる
pub(crate) fn let_go(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id) -> Result<(), End> {
    let gone = ctx.dll_mut().objects.let_go(id).map_err(refused)?;
    clean(ctx, gone)
}

/// 鎖 `id` の裏の面を `new` に替え、前の面を手放す。
///
/// # 契約
/// - 拒む: どちらかのオブジェクトが無いか、数があふれるか、面を返せなければ `End`
/// - 後: 内に持つ物は `new` だけ @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の面を表から外した後で区画を返す途中で止まる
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 片付ける途中で止まる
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
                    Kind::Child(Child::Context(_) | Child::View(_) | Child::State(_) | Child::Query(_) | Child::Shader(_) | Child::Layout(_) | Child::List(_) | Child::Linkage(_) | Child::Instance(..) | Child::ContextState(_)) | Kind::Factory { .. } | Kind::Adapter { .. } | Kind::Output | Kind::Device(_) => {}
                }
                ctx.dll_mut().farewells.extend(guests);
            }
        }
    }
    Ok(())
}

/// ゲストの IID を名前にする。
///
/// # 契約
/// - 拒む: 読めないか、測っていない新しいインターフェイスなら `End`
/// - 後: 表に無い IID は `None`、あればその名前 @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32) -> Result<Option<Iid>, End>)]
pub(crate) fn read_iid(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, iid: u32) -> Result<Option<Iid>, End> {
    use sake::win::abi::{self, Guest};
    let mut bytes = [0u8; 16];
    abi::read_into(ctx.process(), ctx.env(), Va::new(iid), &mut bytes).or_unsupported(api, DxgiCase::BadPointer)?;
    match iid::iid(&bytes) {
        Some(Iid::Direct3d10) => Err(unsupported(api, DxgiCase::Direct3d10Interface)),
        Some(Iid::Later) => Err(unsupported(api, DxgiCase::LaterInterface)),
        name => Ok(name),
    }
}

/// オブジェクト `id` の、`iid` に答える面を `out` へ書き、参照を一つ増やす。
///
/// # 契約
/// - 拒む: 測っていない IID、書けない出力先なら `End`
/// - 後: 答えれば S_OK で面の番地、答えなければ E_NOINTERFACE で NULL を書く @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, (Va, Va)) -> Result<Reply, End>)]
pub(crate) fn hand_out(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, id: Id, (iid, out): (Va, Va)) -> Result<Reply, End> {
    let name = read_iid(ctx, api, iid.get())?;
    let shape = ctx.dll().shape(id)?;
    if name.is_some_and(|name| shape.unported(name)) {
        return Err(unsupported(api, DxgiCase::Direct3d10Interface));
    }
    let answered = name.and_then(|name| shape.answer(name));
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn<I>(&mut Ctx<Dxgi>, &str, Va, I) -> Result<(), End>)]
pub(crate) fn put_words<I: IntoIterator<Item = u32>>(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, out: Va, words: I) -> Result<(), End> {
    let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    put(ctx, api, out.get(), &bytes)
}

/// どの面でも同じ QueryInterface。
///
/// # 契約
/// - 拒む: 面でない、測っていない IID、書けない出力先なら `End`
/// - 後: 答える面があれば S_OK で番地を書いて参照を一つ増やし、無ければ E_NOINTERFACE で NULL を書く。最後のエラーは変えない @test(sake::guests d3d11device::the_default_host_matches_windows) @test(sake::guests dxgifirst::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn query_interface(ctx: &mut Ctx<'_, '_, Dxgi>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IUnknown::QueryInterface";
    let id = ctx.dll().id(API, this.0)?;
    hand_out(ctx, API, id, (iid, out))
}

/// どの面でも同じ AddRef — 増やした後の参照の数を返す。
///
/// # 契約
/// - 拒む: 面でないか、参照の数があふれれば `End`
/// - 後: 増やした後の数 @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 持ち主の数を増やした後であふれる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn add_ref(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    let id = ctx.dll().id("IUnknown::AddRef", this.0)?;
    Ok(Reply::Return(ctx.dll_mut().retain(id)?))
}

/// どの面でも同じ Release — 手放した後の参照の数を返す。
///
/// # 契約
/// - 拒む: 面でないか、区画を返せなければ `End`
/// - 後: 減らした後の数。0 なら、内の参照が無ければオブジェクトは無い @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを消す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn drop_reference(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    let id = ctx.dll().id("IUnknown::Release", this.0)?;
    Ok(Reply::Return(release(ctx, id)?))
}

/// DXGI のオブジェクトの GetParent — 持ち主の、`iid` に答える面を書く。
///
/// # 契約
/// - 拒む: 面でない、鎖の裏の面、測っていない IID、書けない出力先なら `End`
/// - 後: アダプタと鎖は工場、装置はアダプタ、資源は装置の面。答えない IID は E_NOINTERFACE で NULL。持ち主の無い工場は、どの IID でも E_NOINTERFACE で NULL @test(sake::guests dxgifirst::the_default_host_matches_windows) @test(sake::guests dxgimore::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_parent(ctx: &mut Ctx<'_, '_, Dxgi>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIObject::GetParent";
    let id = ctx.dll().id(API, this.0)?;
    let object = ctx.dll().object(id)?;
    if matches!(object.kind, Kind::Factory { .. }) {
        put(ctx, API, out.get(), &0u32.to_le_bytes())?;
        return Ok(Reply::Return(E_NOINTERFACE));
    }
    let parent = match (&object.kind, object.parents()) {
        // 鎖は装置と工場の参照を持つ。
        (Kind::SwapChain(_), [_, factory, ..]) => *factory,
        (_, [parent, ..]) => *parent,
        (_, []) => return Err(state("持ち主の無いオブジェクト")),
    };
    if matches!(ctx.dll().object(parent)?.kind, Kind::SwapChain(_)) {
        return Err(unsupported(API, DxgiCase::BufferParent));
    }
    hand_out(ctx, API, parent, (iid, out))
}

/// IDXGIDeviceSubObject::GetDevice — 鎖・資源・見え方の装置の、`iid` に答える面を書く。
///
/// # 契約
/// - 拒む: 面でない、装置の子でも鎖でもない、測っていない IID、書けない出力先なら `End`
/// - 後: 装置の面で S_OK。答えない IID は E_NOINTERFACE で NULL @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_owner(ctx: &mut Ctx<'_, '_, Dxgi>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIDeviceSubObject::GetDevice";
    let id = ctx.dll().id(API, this.0)?;
    let device = ctx.dll().device_of(id)?;
    hand_out(ctx, API, device, (iid, out))
}
