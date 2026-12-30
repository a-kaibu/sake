//! Direct3D 11: d3d11.dll の `D3D11CreateDevice` と、装置・直ちの文脈・資源の方法。
//!
//! オブジェクトの表は dxgi の状態 ([`Dxgi`]) にあり、処理の関数もその状態を使う (画面へ出す鎖と装置の子が互いを持つので、
//! 参照の数を一つの表で数える)。

pub(crate) use sake_d3d11_core::object::child::Child as Kind;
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

use sake_d3d11_core::resource::Shape as Dimensions;
use sake_d3d11_core::states::Class;
use sake_d3d11_core::view::Role;

use sake_d3d11_core::dxbc::Stage;
use self::shader::Shader;

use sake::win::ole32::com::Interface;

sake::win::leaf::leaf!(D3d11, interfaces &vtables::INTERFACES);

/// この DLL の関数の表。win/d3d11/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &device::APIS,
];

/// 主な面の仮想関数の表。
///
/// # 契約
/// - 後: 種類の表 @test(sake::guests d3d11device::the_default_host_matches_windows) @test(sake::guests d3d11make::the_default_host_matches_windows)
pub(crate) const fn child_interface(child: &Kind) -> &'static Interface {
    match child {
        Kind::Context(_) | Kind::Deferred(_) => &vtables::ID3D11DEVICECONTEXT2,
        Kind::List(_) => &vtables::ID3D11COMMANDLIST,
        Kind::Opened(opened) => self::sharing::opened_interface(*opened),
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
