//! IDirect3D と頂点バッファ・テクスチャ・ビューポートなどの表。

use sake_ddraw_core::draw::{Paint, clear, process};
use sake_ddraw_core::create::buffers;
use sake_ddraw_core::transfer::texture;
use sake_ddraw_core::create::lending::interfaces;
use sake_ddraw_core::create::device::{CreateDevice7, CreateDevice2, CreateDevice3};
use sake_ddraw_core::create::Create;
use sake_ddraw_core::create::lending::query as face_query;
use sake_ddraw_core::release::calls as release_calls;
use sake_ddraw_core::create::lending::handlers as face_calls;
use sake_ddraw_core::create::direct3d as create_d3d;
use sake_ddraw_core::unlink::viewports as unlink_viewports;
use sake_ddraw_core::buffers::calls as buffer_calls;
use sake_ddraw_core::execute::calls as execute_calls;
use sake_ddraw_core::scene::backdrop as backdrop_calls;
use sake_ddraw_core::transformed::calls as transform_calls;
use sake_ddraw_core::directdraw::calls as directdraw;
use sake_ddraw_core::legacy::calls as legacy_calls;
use sake_ddraw_core::scene::viewports as viewport_calls;
use sake_ddraw_core::device7::early as early_calls;
use sake_ddraw_core::scene::calls as scene_calls;
use super::super::surface::surfaces;
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// IDirect3D7。DirectDraw7 のオブジェクトに QueryInterface で得る Direct3D 7 のインターフェイス。
pub static IDIRECT3D7: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3D7",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3D7::QueryInterface", narrow step(surfaces) face_query::QueryInterface)),
        Slot::Api(api!(Ddraw, "IDirect3D7::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3D7::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirect3D7::EnumDevices", narrow step(surfaces) sake_ddraw_core::enumeration::Offered<sake_ddraw_core::enumeration::EnumDevices>)),
        Slot::Api(api!(Ddraw, "IDirect3D7::CreateDevice", narrow step(surfaces) Create<CreateDevice7>)),
        Slot::Api(api!(Ddraw, "IDirect3D7::CreateVertexBuffer", narrow step(surfaces) buffers::CreateVertexBuffer7)),
        Slot::Api(api!(Ddraw, "IDirect3D7::EnumZBufferFormats", narrow step(surfaces) sake_ddraw_core::enumeration::Offered<sake_ddraw_core::enumeration::EnumZBufferFormats>)),
        Slot::Api(api!(Ddraw, "IDirect3D7::EvictManagedTextures", narrow pure(surfaces) legacy_calls::evict_managed_textures)),
    ],
};

/// IDirect3DVertexBuffer。IDirect3D3::CreateVertexBuffer で作る頂点バッファ。
pub static IDIRECT3DVERTEXBUFFER: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DVertexBuffer",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer::QueryInterface", narrow pure(surfaces) face_query::query_interface_child)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer::Lock", narrow pure(surfaces) buffer_calls::vb_lock)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer::Unlock", narrow pure(surfaces) buffer_calls::vb_unlock)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer::ProcessVertices", narrow pure(surfaces) process::process_vertices_early)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer::GetVertexBufferDesc", narrow pure(surfaces) buffer_calls::vb_get_desc)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer::Optimize", narrow pure(surfaces) buffer_calls::optimize)),
    ],
};

/// IDirect3DVertexBuffer7。CreateVertexBuffer で作る頂点バッファ。
pub static IDIRECT3DVERTEXBUFFER7: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DVertexBuffer7",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer7::QueryInterface", narrow pure(surfaces) face_query::query_interface_child)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer7::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer7::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer7::Lock", narrow pure(surfaces) buffer_calls::vb_lock)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer7::Unlock", narrow pure(surfaces) buffer_calls::vb_unlock)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer7::ProcessVertices", narrow pure(surfaces) process::process_vertices)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer7::GetVertexBufferDesc", narrow pure(surfaces) buffer_calls::vb_get_desc)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer7::Optimize", narrow pure(surfaces) buffer_calls::optimize)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer7::ProcessVerticesStrided", narrow pure(surfaces) process::process_vertices_strided)),
    ],
};

/// IDirect3D。DirectDrawCreate の DirectDraw から得る、Direct3D 1〜3 の入口。
pub static IDIRECT3D: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3D",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3D::QueryInterface", narrow step(surfaces) face_query::QueryInterface)),
        Slot::Api(api!(Ddraw, "IDirect3D::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3D::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirect3D::Initialize", narrow pure(surfaces) legacy_calls::initialize_part)),
        Slot::Api(api!(Ddraw, "IDirect3D::EnumDevices", narrow step(surfaces) sake_ddraw_core::enumeration::Offered<sake_ddraw_core::enumeration::EnumDevicesEarly>)),
        Slot::Api(api!(Ddraw, "IDirect3D::CreateLight", narrow step(surfaces) create_d3d::CreateLight)),
        Slot::Api(api!(Ddraw, "IDirect3D::CreateMaterial", narrow step(surfaces) create_d3d::CreateMaterial)),
        Slot::Api(api!(Ddraw, "IDirect3D::CreateViewport", narrow step(surfaces) create_d3d::CreateViewport)),
        Slot::Api(api!(Ddraw, "IDirect3D::FindDevice", narrow pure(surfaces) sake_ddraw_core::enumeration::find_device)),
    ],
};

/// IDirect3D2。Direct3D 5 の入口。
pub static IDIRECT3D2: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3D2",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3D2::QueryInterface", narrow step(surfaces) face_query::QueryInterface)),
        Slot::Api(api!(Ddraw, "IDirect3D2::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3D2::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirect3D2::EnumDevices", narrow step(surfaces) sake_ddraw_core::enumeration::Offered<sake_ddraw_core::enumeration::EnumDevicesEarly>)),
        Slot::Api(api!(Ddraw, "IDirect3D2::CreateLight", narrow step(surfaces) create_d3d::CreateLight)),
        Slot::Api(api!(Ddraw, "IDirect3D2::CreateMaterial", narrow step(surfaces) create_d3d::CreateMaterial)),
        Slot::Api(api!(Ddraw, "IDirect3D2::CreateViewport", narrow step(surfaces) create_d3d::CreateViewport)),
        Slot::Api(api!(Ddraw, "IDirect3D2::FindDevice", narrow pure(surfaces) sake_ddraw_core::enumeration::find_device)),
        Slot::Api(api!(Ddraw, "IDirect3D2::CreateDevice", narrow step(surfaces) Create<CreateDevice2>)),
    ],
};

/// IDirect3D3。Direct3D 6 の入口。
pub static IDIRECT3D3: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3D3",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3D3::QueryInterface", narrow step(surfaces) face_query::QueryInterface)),
        Slot::Api(api!(Ddraw, "IDirect3D3::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3D3::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirect3D3::EnumDevices", narrow step(surfaces) sake_ddraw_core::enumeration::Offered<sake_ddraw_core::enumeration::EnumDevicesEarly>)),
        Slot::Api(api!(Ddraw, "IDirect3D3::CreateLight", narrow step(surfaces) create_d3d::CreateLight)),
        Slot::Api(api!(Ddraw, "IDirect3D3::CreateMaterial", narrow step(surfaces) create_d3d::CreateMaterial)),
        Slot::Api(api!(Ddraw, "IDirect3D3::CreateViewport", narrow step(surfaces) create_d3d::CreateViewport)),
        Slot::Api(api!(Ddraw, "IDirect3D3::FindDevice", narrow pure(surfaces) sake_ddraw_core::enumeration::find_device)),
        Slot::Api(api!(Ddraw, "IDirect3D3::CreateDevice", narrow step(surfaces) Create<CreateDevice3>)),
        Slot::Api(api!(Ddraw, "IDirect3D3::CreateVertexBuffer", narrow step(surfaces) buffers::CreateVertexBuffer3)),
        Slot::Api(api!(Ddraw, "IDirect3D3::EnumZBufferFormats", narrow step(surfaces) sake_ddraw_core::enumeration::Offered<sake_ddraw_core::enumeration::EnumZBufferFormatsEarly>)),
        Slot::Api(api!(Ddraw, "IDirect3D3::EvictManagedTextures", narrow pure(surfaces) legacy_calls::evict_third)),
    ],
};

/// IDirect3DTexture。面から得る、Direct3D 1〜3 のテクスチャ。
pub static IDIRECT3DTEXTURE: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DTexture",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DTexture::QueryInterface", narrow step(surfaces) interfaces::QuerySurface)),
        Slot::Api(api!(Ddraw, "IDirect3DTexture::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DTexture::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirect3DTexture::Initialize", narrow pure(surfaces) legacy_calls::initialize_child)),
        Slot::Api(api!(Ddraw, "IDirect3DTexture::GetHandle", narrow pure(surfaces) early_calls::get_texture_handle)),
        Slot::Api(api!(Ddraw, "IDirect3DTexture::PaletteChanged", narrow pure(surfaces) legacy_calls::palette_changed)),
        Slot::Api(api!(Ddraw, "IDirect3DTexture::Load", narrow step(surfaces) texture::TextureLoad)),
        Slot::Api(api!(Ddraw, "IDirect3DTexture::Unload", narrow pure(surfaces) legacy_calls::unload_texture)),
    ],
};

/// IDirect3DTexture2。Direct3D 5 と 6 のテクスチャ。
pub static IDIRECT3DTEXTURE2: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DTexture2",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DTexture2::QueryInterface", narrow step(surfaces) interfaces::QuerySurface)),
        Slot::Api(api!(Ddraw, "IDirect3DTexture2::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DTexture2::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirect3DTexture2::GetHandle", narrow pure(surfaces) early_calls::get_texture_handle)),
        Slot::Api(api!(Ddraw, "IDirect3DTexture2::PaletteChanged", narrow pure(surfaces) legacy_calls::palette_changed)),
        Slot::Api(api!(Ddraw, "IDirect3DTexture2::Load", narrow step(surfaces) texture::TextureLoad)),
    ],
};

/// IDirect3DExecuteBuffer。
pub static IDIRECT3DEXECUTEBUFFER: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DExecuteBuffer",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DExecuteBuffer::QueryInterface", narrow pure(surfaces) viewport_calls::query_interface_part)),
        Slot::Api(api!(Ddraw, "IDirect3DExecuteBuffer::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DExecuteBuffer::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirect3DExecuteBuffer::Initialize", narrow pure(surfaces) legacy_calls::initialize_child)),
        Slot::Api(api!(Ddraw, "IDirect3DExecuteBuffer::Lock", narrow pure(surfaces) execute_calls::lock_execute_buffer)),
        Slot::Api(api!(Ddraw, "IDirect3DExecuteBuffer::Unlock", narrow pure(surfaces) execute_calls::unlock_execute_buffer)),
        Slot::Api(api!(Ddraw, "IDirect3DExecuteBuffer::SetExecuteData", narrow pure(surfaces) execute_calls::set_execute_data)),
        Slot::Api(api!(Ddraw, "IDirect3DExecuteBuffer::GetExecuteData", narrow pure(surfaces) execute_calls::get_execute_data)),
        Slot::Api(api!(Ddraw, "IDirect3DExecuteBuffer::Validate", narrow pure(surfaces) legacy_calls::validate_execute_buffer)),
        Slot::Api(api!(Ddraw, "IDirect3DExecuteBuffer::Optimize", narrow pure(surfaces) legacy_calls::optimize_execute_buffer)),
    ],
};

/// IDirect3DViewport3。IDirect3DViewport と IDirect3DViewport2 の並びはこの表の頭と同じなので、どの版にもこの表を渡す。
pub static IDIRECT3DVIEWPORT3: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DViewport3",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::QueryInterface", narrow pure(surfaces) viewport_calls::query_interface_part)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::Initialize", narrow pure(surfaces) legacy_calls::initialize_part)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::GetViewport", narrow pure(surfaces) viewport_calls::get_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::SetViewport", narrow pure(surfaces) viewport_calls::set_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::TransformVertices", narrow pure(surfaces) transform_calls::transform_vertices)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::LightElements", narrow pure(surfaces) transform_calls::light_elements)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::SetBackground", narrow pure(surfaces) viewport_calls::set_background)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::GetBackground", narrow pure(surfaces) viewport_calls::get_background)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::SetBackgroundDepth", narrow step(surfaces) sake_ddraw_core::hosted::SetBackgroundDepth)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::GetBackgroundDepth", narrow pure(surfaces) backdrop_calls::get_background_depth)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::Clear", narrow step(surfaces) Paint<clear::ViewportClear>)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::AddLight", narrow pure(surfaces) unlink_viewports::add_light)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::DeleteLight", narrow step(surfaces) unlink_viewports::DeleteViewportLight)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::NextLight", narrow pure(surfaces) viewport_calls::next_light)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::GetViewport2", narrow pure(surfaces) viewport_calls::get_viewport2)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::SetViewport2", narrow pure(surfaces) viewport_calls::set_viewport2)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::SetBackgroundDepth2", narrow step(surfaces) sake_ddraw_core::hosted::SetBackgroundDepth2)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::GetBackgroundDepth2", narrow step(surfaces) face_calls::GetBackgroundDepth2)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::Clear2", narrow step(surfaces) Paint<clear::ViewportClear2>)),
    ],
};

/// IDirect3DMaterial3。IDirect3DMaterial2 も同じ並び。
pub static IDIRECT3DMATERIAL3: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DMaterial3",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DMaterial3::QueryInterface", narrow step(surfaces) face_calls::QueryInterfaceMaterial)),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial3::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial3::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial3::SetMaterial", narrow pure(surfaces) scene_calls::set_d3d_material)),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial3::GetMaterial", narrow pure(surfaces) scene_calls::get_d3d_material)),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial3::GetHandle", narrow pure(surfaces) scene_calls::get_material_handle)),
    ],
};

/// IDirect3DMaterial。
pub static IDIRECT3DMATERIAL: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DMaterial",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DMaterial::QueryInterface", narrow step(surfaces) face_calls::QueryInterfaceMaterial)),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial::Initialize", narrow pure(surfaces) legacy_calls::initialize_part)),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial::SetMaterial", narrow pure(surfaces) scene_calls::set_d3d_material)),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial::GetMaterial", narrow pure(surfaces) scene_calls::get_d3d_material)),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial::GetHandle", narrow pure(surfaces) scene_calls::get_material_handle)),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial::Reserve", narrow pure(surfaces) legacy_calls::reserve_material)),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial::Unreserve", narrow pure(surfaces) legacy_calls::reserve_material)),
    ],
};

/// IDirect3DLight。
pub static IDIRECT3DLIGHT: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DLight",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DLight::QueryInterface", narrow pure(surfaces) viewport_calls::query_interface_part)),
        Slot::Api(api!(Ddraw, "IDirect3DLight::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DLight::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirect3DLight::Initialize", narrow pure(surfaces) legacy_calls::initialize_part)),
        Slot::Api(api!(Ddraw, "IDirect3DLight::SetLight", narrow pure(surfaces) scene_calls::set_d3d_light)),
        Slot::Api(api!(Ddraw, "IDirect3DLight::GetLight", narrow pure(surfaces) scene_calls::get_d3d_light)),
    ],
};
