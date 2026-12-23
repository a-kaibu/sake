//! DXGI と Direct3D 11 のオブジェクトの表: ゲストに見せたポインタ (面) から、オブジェクトと参照の数を引く。
//!
//! 実機 (guest/dxgifirst.golden・d3d11device.golden・d3d11make.golden・d3d11use.golden) の数え方:
//! - 一つのオブジェクトは幾つかの面を持つ。Direct3D 11 のオブジェクトの IUnknown と DXGI の面は、主な面と違う番地である。
//!   参照の数と付けたデータはオブジェクトに一つで、どの面から変えても同じ。
//! - 見せる参照が 0 から 1 になると持ち主の見せる参照を一つ取り、0 に戻ると返す。装置の子は装置、装置はアダプタ、アダプタは
//!   工場、鎖の裏の面は鎖を持つ。
//! - 文脈に結び付けた物は、見せる参照が 0 でも残る (内の参照)。

use std::collections::BTreeMap;

use kome::Resource;

use super::iid::Iid;
use super::private::Private;
use super::swap::Chain;
use super::vtables;
use super::{Dxgi, E_NOINTERFACE};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::DxgiCase;
use crate::win::ctx::Ctx;
use crate::win::d3d11::vtables as d3d11;
use crate::win::d3d11::dxbc::Stage;
use crate::win::d3d11::states::Class;
use crate::win::d3d11::store::Memory;
use crate::win::d3d11::view::Role;
use crate::win::d3d11::{Kind as Child, device::Device};
use crate::win::error::WinError;
use crate::win::ole32::com::{Interface, S_OK};
use crate::win::state;

/// オブジェクトの番号。ゲストのポインタではない (面が幾つもあるので)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::win) struct Id(u32);

/// ゲストに見せる面 (仮想関数の表) の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::win) enum Face {
    /// そのオブジェクトの主な面。
    Main,
    /// 主な面と違う番地の IUnknown。
    Unknown,
    /// 装置の IDXGIDevice3。
    DxgiDevice,
    /// 資源と見え方の IDXGIResource1。
    DxgiResource,
    /// 資源と見え方の IDXGISurface2。
    DxgiSurface,
    /// 文脈の ID3DUserDefinedAnnotation。
    Annotation,
    /// バッファの ID3D10Buffer。
    D3d10Buffer,
}

/// オブジェクトの種類と状態。
#[derive(Debug)]
pub(in crate::win) enum Kind {
    /// IDXGIFactory2。
    Factory {
        /// CreateDXGIFactory1 の工場か (CreateDXGIFactory の工場は IDXGIFactory1 に答えない)。
        first: bool,
    },
    /// IDXGIAdapter2。
    Adapter {
        /// 列挙の番号。
        index: usize,
    },
    /// IDXGIOutput。
    Output,
    /// IDXGISwapChain3。
    SwapChain(Box<Chain>),
    /// ID3D11Device3。
    Device(Box<Device>),
    /// ID3D11DeviceChild。
    Child(Child),
}

/// QueryInterface の答えを決める、オブジェクトの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(in crate::win) enum Shape {
    /// CreateDXGIFactory の工場。
    Factory,
    /// CreateDXGIFactory1 の工場。
    Factory1,
    /// アダプタ。
    Adapter,
    /// 出力。
    Output,
    /// 画面へ出す鎖。
    SwapChain,
    /// 装置。
    Device,
    /// 直ちの文脈。
    Context,
    /// バッファ。
    Buffer,
    /// 番が一つの 1D のテクスチャ。
    Line,
    /// 番が二つ以上の 1D のテクスチャ。
    Lines,
    /// 番が一つの 2D のテクスチャ。
    Plane,
    /// 番が二つ以上の 2D のテクスチャ。
    Planes,
    /// 3D のテクスチャ。
    Volume,
    /// 見え方。
    View(Role),
    /// 状態の物。
    State(Class),
    /// 問い合わせ。
    Query {
        /// ID3D11Predicate にも答えるか。
        predicate: bool,
    },
    /// シェーダ。
    Shader(Stage),
    /// 頂点の並び。
    Layout,
}

impl Shape {
    /// `iid` に答える面。
    ///
    /// # 契約
    /// - 拒む: 答えないインターフェイスは `None`
    /// - 後: 実機の答える面。どの形も IUnknown に答え、DXGI のオブジェクトの IUnknown は主な面、Direct3D 11 のオブジェクトの IUnknown は別の面 @test(sake::guests d3d11device::the_default_host_matches_windows) @test(sake::guests dxgifirst::the_default_host_matches_windows) @kani(dxgi_every_object_is_an_unknown)
    pub(in crate::win) const fn answer(self, iid: Iid) -> Option<Face> {
        let dxgi = matches!(self, Shape::Factory | Shape::Factory1 | Shape::Adapter | Shape::Output | Shape::SwapChain);
        if matches!(iid, Iid::Unknown) && !dxgi {
            return Some(Face::Unknown);
        }
        match (self, iid) {
            (Shape::Factory | Shape::Factory1, Iid::Unknown | Iid::DxgiObject | Iid::DxgiFactory | Iid::DxgiFactory2)
            | (Shape::Factory1, Iid::DxgiFactory1)
            | (Shape::Adapter, Iid::Unknown | Iid::DxgiObject | Iid::DxgiAdapter | Iid::DxgiAdapter1 | Iid::DxgiAdapter2)
            | (Shape::Output, Iid::Unknown | Iid::DxgiObject | Iid::DxgiOutput)
            | (
                Shape::SwapChain,
                Iid::Unknown | Iid::DxgiObject | Iid::DxgiDeviceSubObject | Iid::DxgiSwapChain | Iid::DxgiSwapChain1 | Iid::DxgiSwapChain2 | Iid::DxgiSwapChain3,
            )
            | (Shape::Device, Iid::Device | Iid::Device1 | Iid::Device2 | Iid::Device3)
            | (Shape::Context, Iid::DeviceContext | Iid::DeviceContext1 | Iid::DeviceContext2 | Iid::DeviceChild)
            | (Shape::Query { .. }, Iid::Asynchronous | Iid::Query)
            | (Shape::Query { predicate: true }, Iid::Predicate)
            | (Shape::Shader(Stage::Vertex), Iid::VertexShader)
            | (Shape::Shader(Stage::Pixel), Iid::PixelShader)
            | (Shape::Shader(Stage::Geometry), Iid::GeometryShader)
            | (Shape::Shader(Stage::Hull), Iid::HullShader)
            | (Shape::Shader(Stage::Domain), Iid::DomainShader)
            | (Shape::Shader(Stage::Compute), Iid::ComputeShader)
            | (Shape::Layout, Iid::InputLayout) => Some(Face::Main),
            (Shape::Device, Iid::DxgiObject | Iid::DxgiDevice | Iid::DxgiDevice1 | Iid::DxgiDevice2 | Iid::DxgiDevice3) => Some(Face::DxgiDevice),
            (Shape::Context, Iid::Annotation) => Some(Face::Annotation),
            (Shape::Factory | Shape::Factory1 | Shape::Adapter | Shape::Output | Shape::SwapChain | Shape::Device | Shape::Context, _) => None,
            (_, Iid::DeviceChild) => Some(Face::Main),
            (Shape::Buffer | Shape::Line | Shape::Lines | Shape::Plane | Shape::Planes | Shape::Volume, _) => self.resource_answer(iid),
            (Shape::View(role), _) => match (role, iid) {
                (_, Iid::View)
                | (Role::Shader, Iid::ShaderResourceView)
                | (Role::Target, Iid::RenderTargetView)
                | (Role::Depth, Iid::DepthStencilView)
                | (Role::Unordered, Iid::UnorderedAccessView) => Some(Face::Main),
                (Role::Shader, Iid::DxgiObject | Iid::DxgiDeviceSubObject | Iid::DxgiSurface) => Some(Face::DxgiSurface),
                _ => None,
            },
            (Shape::State(class), _) => match (class, iid) {
                (Class::Blend, Iid::BlendState | Iid::BlendState1)
                | (Class::Depth, Iid::DepthStencilState)
                | (Class::Raster, Iid::RasterizerState | Iid::RasterizerState1)
                | (Class::Sampler, Iid::SamplerState) => Some(Face::Main),
                _ => None,
            },
            (Shape::Query { .. } | Shape::Shader(_) | Shape::Layout, _) => None,
        }
    }

    /// 資源の、`iid` に答える面 (IUnknown と ID3D11DeviceChild を除く)。
    ///
    /// # 契約
    /// - 前: 自分は資源の形 @caller
    /// - 拒む: 答えないインターフェイスは `None`
    /// - 後: DXGI の面は資源の面、番が一つの 1D と 2D のテクスチャとバッファは IDXGISurface2 までの面も持つ @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake::guests d3d11lines::the_default_host_matches_windows)
    const fn resource_answer(self, iid: Iid) -> Option<Face> {
        match (self, iid) {
            (_, Iid::Resource)
            | (Shape::Buffer, Iid::Buffer)
            | (Shape::Line | Shape::Lines, Iid::Texture1D)
            | (Shape::Plane | Shape::Planes, Iid::Texture2D)
            | (Shape::Volume, Iid::Texture3D) => Some(Face::Main),
            (_, Iid::DxgiObject | Iid::DxgiDeviceSubObject | Iid::DxgiResource | Iid::DxgiResource1) => Some(Face::DxgiResource),
            (Shape::Buffer | Shape::Line | Shape::Plane, Iid::DxgiSurface | Iid::DxgiSurface1 | Iid::DxgiSurface2) => Some(Face::DxgiSurface),
            (Shape::Buffer, Iid::D3d10Buffer) => Some(Face::D3d10Buffer),
            _ => None,
        }
    }
}

impl Kind {
    /// QueryInterface の答えを決める形。
    ///
    /// # 契約
    /// - 後: 種類の形 @test(sake::guests d3d11device::the_default_host_matches_windows)
    const fn shape(&self) -> Shape {
        match self {
            Kind::Factory { first: false } => Shape::Factory,
            Kind::Factory { first: true } => Shape::Factory1,
            Kind::Adapter { .. } => Shape::Adapter,
            Kind::Output => Shape::Output,
            Kind::SwapChain(_) => Shape::SwapChain,
            Kind::Device(_) => Shape::Device,
            Kind::Child(child) => child.shape(),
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

/// 一つのオブジェクト。
#[derive(Debug)]
pub(in crate::win) struct Object {
    /// 見せる参照の数。
    refs: u32,
    /// 内の参照の数 (文脈の結び付き・見え方の資源・装置の文脈)。
    holds: u32,
    /// 見せる参照がある間、見せる参照を持つ相手 (二つ持てば二度並べる)。
    parents: Vec<Id>,
    /// 生きている間、内の参照を持つ相手。
    held: Vec<Id>,
    /// 今ある面の番地。
    faces: BTreeMap<Face, u32>,
    /// 付けたデータ。
    pub(super) private: Private,
    /// 種類と状態。
    pub(in crate::win) kind: Kind,
}

impl Object {
    /// ゲストが参照を持っているか。
    ///
    /// # 契約
    /// - 後: 見せる参照が 0 でなければ真 @test(sake::guests d3d11swap::the_default_host_matches_windows)
    pub(super) const fn visible(&self) -> bool {
        self.refs != 0
    }
}

/// オブジェクトの表。
#[derive(Debug, Default)]
pub(super) struct Objects {
    /// 番号からオブジェクトへ。
    all: BTreeMap<Id, Object>,
    /// 面の番地からオブジェクトの番号へ。
    faces: BTreeMap<u32, Id>,
    /// 次に渡す番号。
    next: u32,
}

/// 見せる参照を一つ手放した後の数と、することの組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) enum Lowered {
    /// 残る参照の数 (0 でない)。
    Left(u32),
    /// 見せる参照が無くなったが、内の参照が残る。
    Hidden,
    /// どちらの参照も無い。
    Gone,
}

/// 見せる参照 `refs` と内の参照 `holds` から、見せる参照を一つ手放す。
///
/// # 契約
/// - 後: 残る数、0 になれば内の参照があるかどうか (0 は 0 のまま) @kani(dxgi_released_references)
///
/// 篩型で絞らない: 数はどの値でも (引くだけ)
#[flux_rs::spec(fn(u32, u32) -> Lowered)]
pub(super) const fn lower(refs: u32, holds: u32) -> Lowered {
    match (refs.saturating_sub(1), holds) {
        (0, 0) => Lowered::Gone,
        (0, _) => Lowered::Hidden,
        (left, _) => Lowered::Left(left),
    }
}

impl Dxgi {
    /// 面 `this` のオブジェクトの番号。
    ///
    /// # 契約
    /// - 拒む: どの面でもなければ `End`
    /// - 後: 面を持つオブジェクト
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<Id, End>)]
    pub(in crate::win) fn id(&self, api: &'static str, this: u32) -> Result<Id, End> {
        self.objects.faces.get(&this).copied().ok_or(unsupported(api, DxgiCase::NotObject))
    }

    /// 番号 `id` のオブジェクト。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の不変条件の違反
    /// - 後: そのオブジェクト
    /// - 失敗: 何も変えない
    pub(in crate::win) fn object(&self, id: Id) -> Result<&Object, End> {
        self.objects.all.get(&id).ok_or(state("DXGI のオブジェクトが無い"))
    }

    /// [`Dxgi::object`] の書き換えられる形。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の不変条件の違反
    /// - 後: そのオブジェクト (自らは変えない)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(in crate::win) fn object_mut(&mut self, id: Id) -> Result<&mut Object, End> {
        self.objects.all.get_mut(&id).ok_or(state("DXGI のオブジェクトが無い"))
    }

    /// 全てのオブジェクトの番号。
    ///
    /// # 契約
    /// - 後: 作った順の番号
    /// - 失敗: 何も変えない
    pub(in crate::win) fn ids(&self) -> impl Iterator<Item = Id> + '_ {
        self.objects.all.keys().copied()
    }

    /// 面 `this` の装置の番号と状態。
    ///
    /// # 契約
    /// - 拒む: 装置の面でなければ `End`
    /// - 後: 装置
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<(Id, &Device), End>)]
    pub(in crate::win) fn device(&self, api: &'static str, this: u32) -> Result<(Id, &Device), End> {
        let id = self.id(api, this)?;
        let Kind::Device(device) = &self.object(id)?.kind else {
            return Err(unsupported(api, DxgiCase::NotDevice));
        };
        Ok((id, device))
    }

    /// 面 `this` のアダプタの番号と、列挙の番号。
    ///
    /// # 契約
    /// - 拒む: アダプタの面でなければ `End`
    /// - 後: アダプタ
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<(Id, usize), End>)]
    pub(in crate::win) fn adapter(&self, api: &'static str, this: u32) -> Result<(Id, usize), End> {
        let id = self.id(api, this)?;
        let Kind::Adapter { index } = self.object(id)?.kind else {
            return Err(unsupported(api, DxgiCase::NotAdapter));
        };
        Ok((id, index))
    }

    /// 装置が生きている間ずっと持つ、最初の相手 (直ちの文脈)。
    ///
    /// # 契約
    /// - 拒む: 相手が無いか、オブジェクトが無ければ内部の不変条件の違反
    /// - 後: 装置の直ちの文脈
    /// - 失敗: 何も変えない
    pub(in crate::win) fn kept(&self, id: Id) -> Result<Id, End> {
        self.object(id)?.held.first().copied().ok_or(state("装置の直ちの文脈が無い"))
    }

    /// オブジェクト `id` に、生きている間 `other` の内の参照を一つ持たせる。
    ///
    /// # 契約
    /// - 拒む: どちらかのオブジェクトが無いか、数があふれれば `End`
    /// - 後: `other` の内の参照が一つ増え、`id` が消えるときに返る
    /// - 変える: self
    /// - 失敗: 変えうる self — `other` の内の参照を増やした後で止まる
    pub(in crate::win) fn keep(&mut self, id: Id, other: Id) -> Result<(), End> {
        self.hold(other)?;
        self.object_mut(id)?.held.push(other);
        Ok(())
    }

    /// 見せる参照を持つ最初の相手。
    ///
    /// # 契約
    /// - 拒む: 相手が無いか、オブジェクトが無ければ内部の不変条件の違反
    /// - 後: アダプタの工場、装置のアダプタ、装置の子の装置
    /// - 失敗: 何も変えない
    pub(in crate::win) fn parent(&self, id: Id) -> Result<Id, End> {
        self.object(id)?.parents.first().copied().ok_or(state("DXGI のオブジェクトの持ち主が無い"))
    }

    /// オブジェクト `id` の装置 (持ち主をたどる)。
    ///
    /// # 契約
    /// - 拒む: 装置に着かなければ内部の不変条件の違反
    /// - 後: 装置の子と鎖は作った装置、鎖の裏の面は鎖の装置 @test(sake::guests d3d11swap::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    pub(in crate::win) fn device_of(&self, id: Id) -> Result<Id, End> {
        let mut owner = id;
        while !matches!(self.object(owner)?.kind, Kind::Device(_)) {
            owner = self.parent(owner)?;
        }
        Ok(owner)
    }

    /// 鎖 `id` が内に持つ裏の面を `new` に替える (前の面の内の参照は呼び出し側が手放す)。
    ///
    /// # 契約
    /// - 拒む: どちらかのオブジェクトが無いか、数があふれれば `End`
    /// - 後: 内に持つ物は `new` だけ。`new` の内の参照が一つ増える @test(sake::guests d3d11swap::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — `new` の内の参照を増やした後で止まる
    pub(super) fn exchange(&mut self, id: Id, new: Id) -> Result<(), End> {
        self.hold(new)?;
        self.object_mut(id)?.held = vec![new];
        Ok(())
    }

    /// 見せる参照の無いオブジェクトを表に置く。
    ///
    /// # 契約
    /// - 拒む: 番号が尽きれば `Limit(Objects)`
    /// - 後: 新しい番号。参照はどちらも 0
    /// - 変える: self
    /// - 失敗: 何も変えない
    fn adopt(&mut self, kind: Kind, parents: Vec<Id>, held: Vec<Id>) -> Result<Id, End> {
        let id = Id(self.objects.next);
        self.objects.next = self.objects.next.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
        let object = Object { refs: 0, holds: 0, parents, held, faces: BTreeMap::new(), private: Private::default(), kind };
        self.objects.all.insert(id, object);
        Ok(id)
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
    pub(in crate::win) fn retain(&mut self, id: Id) -> Result<u32, End> {
        let object = self.object_mut(id)?;
        object.refs = object.refs.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
        let refs = object.refs;
        if refs == 1 {
            for parent in object.parents.clone() {
                self.retain(parent)?;
            }
        }
        Ok(refs)
    }

    /// 内の参照を一つ増やす。
    ///
    /// # 契約
    /// - 拒む: オブジェクトが無いか、数があふれれば `End`
    /// - 後: 内の参照が一つ増える
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(in crate::win) fn hold(&mut self, id: Id) -> Result<(), End> {
        let object = self.object_mut(id)?;
        object.holds = object.holds.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
        Ok(())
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
pub(in crate::win) fn make(ctx: &mut Ctx<'_, '_, Dxgi>, kind: Kind, parents: Vec<Id>, held: Vec<Id>) -> Result<u32, End> {
    let id = place(ctx.dll_mut(), kind, parents, held)?;
    ctx.dll_mut().retain(id)?;
    face(ctx, id, Face::Main)
}

/// `kind` のオブジェクトを、見せる参照 0 で作る (内の参照だけで生きる物)。
///
/// # 契約
/// - 拒む: 相手が無い、番号・参照の数が尽きれば `End`
/// - 後: `held` の内の参照を一つずつ持つ、参照 0 のオブジェクト
/// - 変える: dxgi
/// - 失敗: 変えうる dxgi — 相手の参照を増やした後で止まる
pub(in crate::win) fn place(dxgi: &mut Dxgi, kind: Kind, parents: Vec<Id>, held: Vec<Id>) -> Result<Id, End> {
    for other in &held {
        dxgi.hold(*other)?;
    }
    dxgi.adopt(kind, parents, held)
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
pub(in crate::win) fn face(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id, face: Face) -> Result<u32, End> {
    let object = ctx.dll().object(id)?;
    if let Some(addr) = object.faces.get(&face) {
        return Ok(*addr);
    }
    let addr = ctx.com_object(object.kind.interface(face))?;
    let dxgi = ctx.dll_mut();
    dxgi.object_mut(id)?.faces.insert(face, addr);
    dxgi.objects.faces.insert(addr, id);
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
pub(in crate::win) fn release(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id) -> Result<u32, End> {
    let object = ctx.dll_mut().object_mut(id)?;
    let lowered = lower(object.refs, object.holds);
    let Lowered::Left(left) = lowered else {
        object.refs = 0;
        let parents = object.parents.clone();
        if lowered == Lowered::Gone {
            destroy(ctx, id)?;
        }
        for parent in parents {
            release(ctx, parent)?;
        }
        return Ok(0);
    };
    object.refs = left;
    Ok(left)
}

/// 内の参照を一つ手放す。どちらの参照も無ければ消す。
///
/// # 契約
/// - 拒む: オブジェクトが無いか、内の参照が無いか、面を返せなければ `End`
/// - 後: 内の参照が一つ減り、最後なら消える @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを外した後で区画を返す途中で止まる
pub(in crate::win) fn let_go(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id) -> Result<(), End> {
    let object = ctx.dll_mut().object_mut(id)?;
    object.holds = object.holds.checked_sub(1).ok_or(state("内の参照が無いオブジェクトを手放す"))?;
    if object.holds == 0 && object.refs == 0 { destroy(ctx, id) } else { Ok(()) }
}

/// どちらの参照も無いオブジェクトを表から外し、面と、持っていた内の参照と、ゲストのメモリの中身を返す。
///
/// # 契約
/// - 前: 見せる参照も内の参照も無い @caller
/// - 拒む: オブジェクトが無いか、面を返せなければ `End`
/// - 後: オブジェクトも面も無い。持っていた物の内の参照が一つずつ減る
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを外した後で区画を返す途中で止まる
fn destroy(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id) -> Result<(), End> {
    let objects = &mut ctx.dll_mut().objects;
    let object = objects.all.remove(&id).ok_or(state("消す DXGI のオブジェクトが無い"))?;
    for addr in object.faces.values() {
        objects.faces.remove(addr);
    }
    for addr in object.faces.into_values() {
        ctx.free_com_object(addr)?;
    }
    let guests = object.private.guests();
    part_with(ctx, object.kind, object.held)?;
    ctx.dll_mut().farewells.extend(guests);
    Ok(())
}

/// 消えた種類 `kind` のオブジェクトの持つ物を手放す。`held` は生きている間持っていた相手。
///
/// # 契約
/// - 拒む: 持ち主の数が合わないか、確保を返せなければ `End`
/// - 後: 内の参照と、画面へ出す面のゲストの確保を返す @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 手放す途中で止まる
fn part_with(ctx: &mut Ctx<'_, '_, Dxgi>, kind: Kind, held: Vec<Id>) -> Result<(), End> {
    let child = match kind {
        Kind::Child(child) => child,
        Kind::SwapChain(_) => return dismantle(ctx, held),
        Kind::Factory { .. } | Kind::Adapter { .. } | Kind::Output | Kind::Device(_) => return held.into_iter().try_for_each(|other| let_go(ctx, other)),
    };
    for other in held.into_iter().chain(child.holding()) {
        let_go(ctx, other)?;
    }
    match child {
        Child::Resource(resource) => match resource.memory {
            Memory::Guest(base) => super::needs::release_surface(ctx, base),
            Memory::Host(_) => Ok(()),
        },
        Child::Context(_) | Child::View(_) | Child::State(_) | Child::Query(_) | Child::Shader(_) | Child::Layout(_) => Ok(()),
    }
}

/// 消えた鎖の裏の面 `buffers` を手放す。
///
/// # 契約
/// - 拒む: 裏の面を見る見え方が文脈に残るか、面を返せなければ `End`
/// - 後: 裏の面も無い。最後のエラーは ERROR_FILE_NOT_FOUND @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 裏の面を手放した後で止まる
fn dismantle(ctx: &mut Ctx<'_, '_, Dxgi>, buffers: Vec<Id>) -> Result<(), End> {
    for buffer in buffers {
        let_go(ctx, buffer)?;
        if ctx.dll().objects.all.contains_key(&buffer) {
            return Err(unsupported("IDXGISwapChain::Release", DxgiCase::ChainBufferBound));
        }
    }
    ctx.set_last_error(WinError::FILE_NOT_FOUND)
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
pub(in crate::win) fn read_iid(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, iid: u32) -> Result<Option<Iid>, End> {
    use crate::win::abi::{self, Guest};
    let mut bytes = [0u8; 16];
    abi::read_into(ctx.process(), ctx.env(), Va::new(iid), &mut bytes).or_unsupported(api, DxgiCase::BadPointer)?;
    match Iid::of(&bytes) {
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win) fn hand_out(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, id: Id, (iid, out): (u32, u32)) -> Result<Reply, End> {
    let name = read_iid(ctx, api, iid)?;
    let answered = name.and_then(|name| ctx.dll().object(id).map(|object| object.kind.shape().answer(name)).transpose()).transpose()?;
    let addr = match answered {
        Some(answered) => {
            ctx.dll_mut().retain(id)?;
            face(ctx, id, answered)?
        }
        None => 0,
    };
    put(ctx, api, out, &addr.to_le_bytes())?;
    Ok(Reply::Return(if addr == 0 { E_NOINTERFACE } else { S_OK }))
}

/// ゲストの `addr` へ `bytes` を書く。
///
/// # 契約
/// - 拒む: 書けない番地 (NULL を含む) は `End`
/// - 後: `bytes` を書く
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地とバイト列はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32, &[u8]) -> Result<(), End>)]
pub(in crate::win) fn put(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, addr: u32, bytes: &[u8]) -> Result<(), End> {
    use crate::win::abi::{self, Guest};
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(addr), bytes).or_unsupported(api, DxgiCase::BadPointer)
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win) fn query_interface(ctx: &mut Ctx<'_, '_, Dxgi>, (this, iid, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IUnknown::QueryInterface";
    let id = ctx.dll().id(API, this)?;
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win) fn add_ref(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (u32,)) -> Result<Reply, End> {
    let id = ctx.dll().id("IUnknown::AddRef", this)?;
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win) fn drop_reference(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (u32,)) -> Result<Reply, End> {
    let id = ctx.dll().id("IUnknown::Release", this)?;
    Ok(Reply::Return(release(ctx, id)?))
}

/// DXGI のオブジェクトの GetParent — 持ち主の、`iid` に答える面を書く。
///
/// # 契約
/// - 拒む: 面でない、持ち主の無いオブジェクト (工場)、鎖の裏の面、測っていない IID、書けない出力先なら `End`
/// - 後: アダプタと鎖は工場、装置はアダプタ、資源は装置の面。答えない IID は E_NOINTERFACE で NULL @test(sake::guests dxgifirst::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_parent(ctx: &mut Ctx<'_, '_, Dxgi>, (this, iid, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDXGIObject::GetParent";
    let id = ctx.dll().id(API, this)?;
    let object = ctx.dll().object(id)?;
    let parent = match (&object.kind, object.parents.as_slice()) {
        // 鎖は装置と工場の参照を持つ。
        (Kind::SwapChain(_), [_, factory, ..]) => *factory,
        (_, [parent, ..]) => *parent,
        (_, []) => return Err(unsupported(API, DxgiCase::FactoryParent)),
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_owner(ctx: &mut Ctx<'_, '_, Dxgi>, (this, iid, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDXGIDeviceSubObject::GetDevice";
    let id = ctx.dll().id(API, this)?;
    let device = ctx.dll().device_of(id)?;
    hand_out(ctx, API, device, (iid, out))
}
