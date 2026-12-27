//! Direct3D 11: d3d11.dll の `D3D11CreateDevice` と、装置・直ちの文脈・資源の方法。
//!
//! オブジェクトの表は dxgi の状態 ([`Dxgi`]) にあり、処理の関数もその状態を使う (画面へ出す鎖と装置の子が互いを持つので、
//! 参照の数を一つの表で数える)。

mod command;
pub mod cases;
mod constants;
pub(crate) mod bind;
mod clear;
mod compute;
mod context;
mod context_state;
mod copy;
pub(crate) mod create;
pub(crate) mod device;
mod device10;
mod draw;
mod features;
mod formats;
mod input;
pub(crate) mod keyed;
mod linkage;
mod map;
pub(crate) mod multithread;
mod query;
mod raster;
mod resolve;
pub(crate) mod resource;
mod shader;
mod shrink;
pub(crate) mod sharing;
mod subres;
pub(crate) mod states;
pub(crate) mod store;
pub(crate) mod surface;
mod ten;
pub(crate) mod view;
pub mod vtables;

use sake_d3d11_core::resource::{MISC_STRUCTURED, Shape as Dimensions};
use sake_d3d11_core::states::Class;
use sake_d3d11_core::view::Role;
use sake_save::Save;
use std::rc::Rc;

use sake_d3d11_core::pipeline::Pipeline;
use sake_d3d11_core::dxbc::Stage;
use sake_d3d11_core::query::Query;
use sake_d3d11_core::linkage::{Instance, Names};
use self::resource::Resource;
use self::shader::Shader;
use sake_d3d11_core::vertices::Place;
use self::states::State;
use self::view::View;

use sake_d3d11_core::faces::Shape;
use sake_d3d11_core::lives::Id;
use self::command::{Command, Deferred};
use sake_d3d11_core::context_state::Stored;
use sake::win::ole32::com::Interface;

/// 装置の子の種類と状態。
#[derive(Debug, Save)]
pub(crate) enum Kind {
    /// ID3D11DeviceContext2 (直ちの文脈)。
    #[save(1)]
    Context(#[save(1)] Box<Pipeline<Id>>),
    /// ID3D11Buffer・ID3D11Texture2D・ID3D11Texture3D。
    #[save(2)]
    Resource(#[save(1)] Box<Resource>),
    /// ID3D11View。
    #[save(3)]
    View(#[save(1)] View),
    /// 状態の物。
    #[save(4)]
    State(#[save(1)] State),
    /// ID3D11Query・ID3D11Predicate。
    #[save(5)]
    Query(#[save(1)] Query),
    /// ID3D11VertexShader・ID3D11PixelShader。
    #[save(6)]
    Shader(#[save(1)] Shader),
    /// ID3D11InputLayout。
    #[save(7)]
    Layout(#[save(1)] Rc<Vec<Place>>),
    /// ID3D11DeviceContext2 (遅延コンテキスト)。
    #[save(8)]
    Deferred(#[save(1)] Box<Deferred>),
    /// ID3D11CommandList。
    #[save(9)]
    List(#[save(1)] Rc<Vec<Command>>),
    /// ID3D11ClassLinkage。
    #[save(10)]
    Linkage(#[save(1)] Box<Names>),
    /// ID3D11ClassInstance と、作った結び付き。
    #[save(11)]
    Instance(#[save(1)] Id, #[save(2)] Box<Instance>),
    /// ID3DDeviceContextState。
    #[save(12)]
    ContextState(#[save(1)] Box<Stored<Id>>),
    /// OpenSharedResource で開いた資源。
    #[save(13)]
    Opened(#[save(1)] self::sharing::Opened),
}

impl Kind {
    /// QueryInterface の答えを決める形。
    ///
    /// # 契約
    /// - 後: 種類の形 @test(sake::guests d3d11device::the_default_host_matches_windows) @test(sake::guests d3d11make::the_default_host_matches_windows)
    pub(crate) const fn shape(&self, multithread: bool) -> Shape {
        match self {
            Kind::Context(_) => Shape::Context { multithread },
            // 遅延コンテキストは ID3D11Multithread に答えない (guest/d3d11deferred.golden)。
            Kind::Deferred(_) => Shape::Context { multithread: false },
            Kind::List(_) => Shape::CommandList,
            Kind::Resource(resource) => match resource.shape {
                Dimensions::Buffer => Shape::Buffer { structured: resource.misc & MISC_STRUCTURED != 0 },
                Dimensions::Line if resource.subs() == 1 => Shape::Line,
                Dimensions::Line => Shape::Lines,
                Dimensions::Plane if resource.subs() == 1 => Shape::Plane,
                Dimensions::Plane => Shape::Planes,
                Dimensions::Volume => Shape::Volume,
            },
            Kind::Opened(opened) => opened.shape(),
            Kind::View(view) => Shape::View(view.role, false),
            Kind::State(state) => Shape::State(state.class),
            Kind::Query(query) => Shape::Query { predicate: query.predicate(), legacy: query.kind <= 7 },
            Kind::Shader(shader) => Shape::Shader(shader.stage),
            Kind::Layout(_) => Shape::Layout,
            Kind::Linkage(_) => Shape::ClassLinkage,
            Kind::ContextState(_) => Shape::ContextState,
            Kind::Instance(..) => Shape::ClassInstance,
        }
    }

    /// 主な面の仮想関数の表。
    ///
    /// # 契約
    /// - 後: 種類の表 @test(sake::guests d3d11device::the_default_host_matches_windows) @test(sake::guests d3d11make::the_default_host_matches_windows)
    pub(crate) const fn interface(&self) -> &'static Interface {
        match self {
            Kind::Context(_) | Kind::Deferred(_) => &vtables::ID3D11DEVICECONTEXT2,
            Kind::List(_) => &vtables::ID3D11COMMANDLIST,
            Kind::Opened(opened) => opened.interface(),
            Kind::Resource(resource) => match resource.shape {
                Dimensions::Buffer => &vtables::ID3D11BUFFER,
                Dimensions::Line => &vtables::ID3D11TEXTURE1D,
                Dimensions::Plane => &vtables::ID3D11TEXTURE2D1,
                Dimensions::Volume => &vtables::ID3D11TEXTURE3D1,
            },
            Kind::View(view) => match view.role {
                Role::Shader => &vtables::ID3D11SHADERRESOURCEVIEW1,
                Role::Target => &vtables::ID3D11RENDERTARGETVIEW1,
                Role::Depth => &vtables::ID3D11DEPTHSTENCILVIEW,
                Role::Unordered => &vtables::ID3D11UNORDEREDACCESSVIEW1,
            },
            Kind::State(state) => match state.class {
                Class::Blend => &vtables::ID3D11BLENDSTATE1,
                Class::Depth => &vtables::ID3D11DEPTHSTENCILSTATE,
                Class::Raster => &vtables::ID3D11RASTERIZERSTATE2,
                Class::Sampler => &vtables::ID3D11SAMPLERSTATE,
            },
            Kind::Query(query) if query.predicate() => &vtables::ID3D11QUERY,
            Kind::Query(_) => &vtables::ID3D11QUERY1,
            // どの段のシェーダも、表は ID3D11DeviceChild の並び。
            Kind::Shader(Shader { stage: Stage::Vertex, .. }) => &vtables::ID3D11VERTEXSHADER,
            Kind::Shader(_) => &vtables::ID3D11PIXELSHADER,
            Kind::Layout(_) => &vtables::ID3D11INPUTLAYOUT,
            Kind::Linkage(_) => &vtables::ID3D11CLASSLINKAGE,
            Kind::ContextState(_) => &vtables::ID3DDEVICECONTEXTSTATE,
            Kind::Instance(..) => &vtables::ID3D11CLASSINSTANCE,
        }
    }

    /// 自分の状態の中で内の参照を持つ物。
    ///
    /// # 契約
    /// - 後: 文脈は結び付けた物、他は無い @test(sake::guests d3d11use::the_default_host_matches_windows)
    pub(crate) fn holding(&self) -> Vec<Id> {
        match self {
            Kind::Context(pipeline) => pipeline.all().into_iter().chain(pipeline.state).collect(),
            Kind::ContextState(stored) => stored.pipeline.all(),
            Kind::Deferred(deferred) => deferred.holding(),
            Kind::List(commands) => commands.iter().flat_map(Command::objects).collect(),
            Kind::Resource(_) | Kind::View(_) | Kind::State(_) | Kind::Query(_) | Kind::Shader(_) | Kind::Layout(_) | Kind::Linkage(_) | Kind::Instance(..) | Kind::Opened(_) => Vec::new(),
        }
    }
}

sake::win::leaf::leaf!(D3d11, interfaces &vtables::INTERFACES);

/// この DLL の関数の表。win/d3d11/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &device::APIS,
];
