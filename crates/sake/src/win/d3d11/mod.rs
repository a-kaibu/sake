//! Direct3D 11: d3d11.dll の `D3D11CreateDevice` と、装置・直ちの文脈・資源の方法。
//!
//! オブジェクトの表は dxgi の状態 ([`Dxgi`]) にあり、処理の関数もその状態を使う (画面へ出す鎖と装置の子が互いを持つので、
//! 参照の数を一つの表で数える)。

pub mod cases;
mod constants;
pub(in crate::win) mod bind;
mod clear;
mod context;
mod copy;
pub(in crate::win) mod create;
pub(in crate::win) mod device;
mod draw;
pub(in crate::win) mod dxbc;
mod encode;
mod features;
pub(in crate::win) mod formats;
mod input;
mod map;
#[cfg(kani)]
mod proofs;
mod query;
mod raster;
pub(in crate::win) mod resource;
mod shader;
pub(in crate::win) mod states;
pub(in crate::win) mod store;
mod unit;
pub(in crate::win) mod view;
pub mod vtables;

use std::rc::Rc;

use self::bind::Pipeline;
use self::dxbc::Stage;
use self::query::Query;
use self::resource::Resource;
use self::shader::{Place, Shader};
use self::states::{Class, State};
use self::view::{Role, View};

use crate::win::dxgi::object::{Id, Shape};
use crate::win::ole32::com::Interface;

/// 装置の子の種類と状態。
#[derive(Debug)]
pub(in crate::win) enum Kind {
    /// ID3D11DeviceContext2 (直ちの文脈)。
    Context(Box<Pipeline>),
    /// ID3D11Buffer・ID3D11Texture2D・ID3D11Texture3D。
    Resource(Box<Resource>),
    /// ID3D11View。
    View(View),
    /// 状態の物。
    State(State),
    /// ID3D11Query・ID3D11Predicate。
    Query(Query),
    /// ID3D11VertexShader・ID3D11PixelShader。
    Shader(Shader),
    /// ID3D11InputLayout。
    Layout(Rc<Vec<Place>>),
}

impl Kind {
    /// QueryInterface の答えを決める形。
    ///
    /// # 契約
    /// - 後: 種類の形 @test(sake::guests d3d11device::the_default_host_matches_windows) @test(sake::guests d3d11make::the_default_host_matches_windows)
    pub(in crate::win) const fn shape(&self) -> Shape {
        match self {
            Kind::Context(_) => Shape::Context,
            Kind::Resource(resource) => match resource.shape {
                resource::Shape::Buffer => Shape::Buffer,
                resource::Shape::Line if resource.subs() == 1 => Shape::Line,
                resource::Shape::Line => Shape::Lines,
                resource::Shape::Plane if resource.subs() == 1 => Shape::Plane,
                resource::Shape::Plane => Shape::Planes,
                resource::Shape::Volume => Shape::Volume,
            },
            Kind::View(view) => Shape::View(view.role),
            Kind::State(state) => Shape::State(state.class),
            Kind::Query(query) => Shape::Query { predicate: query.predicate() },
            Kind::Shader(shader) => Shape::Shader(shader.stage),
            Kind::Layout(_) => Shape::Layout,
        }
    }

    /// 主な面の仮想関数の表。
    ///
    /// # 契約
    /// - 後: 種類の表 @test(sake::guests d3d11device::the_default_host_matches_windows) @test(sake::guests d3d11make::the_default_host_matches_windows)
    pub(in crate::win) const fn interface(&self) -> &'static Interface {
        match self {
            Kind::Context(_) => &vtables::ID3D11DEVICECONTEXT2,
            Kind::Resource(resource) => match resource.shape {
                resource::Shape::Buffer => &vtables::ID3D11BUFFER,
                resource::Shape::Line => &vtables::ID3D11TEXTURE1D,
                resource::Shape::Plane => &vtables::ID3D11TEXTURE2D,
                resource::Shape::Volume => &vtables::ID3D11TEXTURE3D,
            },
            Kind::View(view) => match view.role {
                Role::Shader => &vtables::ID3D11SHADERRESOURCEVIEW,
                Role::Target => &vtables::ID3D11RENDERTARGETVIEW,
                Role::Depth => &vtables::ID3D11DEPTHSTENCILVIEW,
                Role::Unordered => &vtables::ID3D11UNORDEREDACCESSVIEW,
            },
            Kind::State(state) => match state.class {
                Class::Blend => &vtables::ID3D11BLENDSTATE1,
                Class::Depth => &vtables::ID3D11DEPTHSTENCILSTATE,
                Class::Raster => &vtables::ID3D11RASTERIZERSTATE1,
                Class::Sampler => &vtables::ID3D11SAMPLERSTATE,
            },
            Kind::Query(_) => &vtables::ID3D11QUERY,
            // どの段のシェーダも、表は ID3D11DeviceChild の並び。
            Kind::Shader(Shader { stage: Stage::Vertex, .. }) => &vtables::ID3D11VERTEXSHADER,
            Kind::Shader(_) => &vtables::ID3D11PIXELSHADER,
            Kind::Layout(_) => &vtables::ID3D11INPUTLAYOUT,
        }
    }

    /// 自分の状態の中で内の参照を持つ物。
    ///
    /// # 契約
    /// - 後: 文脈は結び付けた物、他は無い @test(sake::guests d3d11use::the_default_host_matches_windows)
    pub(in crate::win) fn holding(&self) -> Vec<Id> {
        match self {
            Kind::Context(pipeline) => pipeline.all(),
            Kind::Resource(_) | Kind::View(_) | Kind::State(_) | Kind::Query(_) | Kind::Shader(_) | Kind::Layout(_) => Vec::new(),
        }
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::D3d11`] の [`crate::win::api::Dll::tables`])。win/d3d11/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &device::APIS,
];
