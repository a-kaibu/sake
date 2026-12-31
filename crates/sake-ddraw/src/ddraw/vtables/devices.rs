//! IDirect3DDevice の表。

use sake_ddraw_core::draw::{Paint, clear, early, execute, immediate, primitives};
use sake_ddraw_core::create::buffers;
use sake_ddraw_core::transfer::texture;
use sake_ddraw_core::create::lending::interfaces;
use sake_ddraw_core::create::lending::query as face_query;
use sake_ddraw_core::release::calls as release_calls;
use sake_ddraw_core::create::lending::handlers as face_calls;
use sake_ddraw_core::unlink::faces as unlink_faces;
use sake_ddraw_core::unlink::viewports as unlink_viewports;
use sake_ddraw_core::pick::calls as pick_calls;
use sake_ddraw_core::spheres::calls as sphere_calls;
use sake_ddraw_core::directdraw::calls as directdraw;
use sake_ddraw_core::legacy::calls as legacy_calls;
use sake_ddraw_core::scene::viewports as viewport_calls;
use sake_ddraw_core::device7::early as early_calls;
use sake_ddraw_core::device7::shading as shading_calls;
use sake_ddraw_core::device7::blocks as block_calls;
use sake_ddraw_core::device7::clip as clip_status_calls;
use sake_ddraw_core::device7::matrices as matrix_calls;
use sake_ddraw_core::device7::state as device_calls;
use super::super::surface::surfaces;
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// IDirect3DDevice7。CreateDevice で作る Direct3D 7 の描画の装置。
pub static IDIRECT3DDEVICE7: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DDevice7",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::QueryInterface", narrow pure(surfaces) face_query::query_interface_child)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetCaps", narrow pure(surfaces) sake_ddraw_core::device7::get_device_caps)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::EnumTextureFormats", narrow step(surfaces) sake_ddraw_core::enumeration::Offered<sake_ddraw_core::enumeration::EnumTextureFormats>)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::BeginScene", narrow pure(surfaces) device_calls::begin_scene)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::EndScene", narrow pure(surfaces) device_calls::end_scene)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetDirect3D", narrow pure(surfaces) device_calls::get_direct3d)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::SetRenderTarget", narrow step(surfaces) unlink_faces::SetRenderTarget)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetRenderTarget", narrow pure(surfaces) device_calls::get_render_target)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::Clear", narrow step(surfaces) Paint<clear::DeviceClear>)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::SetTransform", narrow pure(surfaces) device_calls::set_transform)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetTransform", narrow pure(surfaces) device_calls::get_transform)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::SetViewport", narrow pure(surfaces) device_calls::set_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::MultiplyTransform", narrow pure(surfaces) device_calls::multiply_transform)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetViewport", narrow pure(surfaces) device_calls::get_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::SetMaterial", narrow pure(surfaces) shading_calls::set_material)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetMaterial", narrow pure(surfaces) shading_calls::get_material)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::SetLight", narrow pure(surfaces) shading_calls::set_light)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetLight", narrow pure(surfaces) shading_calls::get_light)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::SetRenderState", narrow pure(surfaces) device_calls::set_render_state)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetRenderState", narrow pure(surfaces) device_calls::get_render_state)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::BeginStateBlock", narrow pure(surfaces) block_calls::begin_state_block)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::EndStateBlock", narrow pure(surfaces) block_calls::end_state_block)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::PreLoad", narrow pure(surfaces) clip_status_calls::pre_load)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::DrawPrimitive", narrow step(surfaces) Paint<primitives::DrawPrimitive>)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::DrawIndexedPrimitive", narrow step(surfaces) Paint<primitives::DrawIndexedPrimitive>)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::SetClipStatus", narrow pure(surfaces) clip_status_calls::set_clip_status)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetClipStatus", narrow pure(surfaces) clip_status_calls::get_clip_status)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::DrawPrimitiveStrided", narrow step(surfaces) Paint<primitives::DrawPrimitiveStrided>)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::DrawIndexedPrimitiveStrided", narrow step(surfaces) Paint<primitives::DrawIndexedPrimitiveStrided>)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::DrawPrimitiveVB", narrow step(surfaces) Paint<primitives::DrawPrimitiveVb>)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::DrawIndexedPrimitiveVB", narrow step(surfaces) Paint<primitives::DrawIndexedPrimitiveVb>)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::ComputeSphereVisibility", narrow pure(surfaces) sphere_calls::compute_sphere_visibility)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetTexture", narrow pure(surfaces) shading_calls::get_texture)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::SetTexture", narrow step(surfaces) unlink_faces::SetTexture)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetTextureStageState", narrow pure(surfaces) shading_calls::get_texture_stage_state)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::SetTextureStageState", narrow pure(surfaces) shading_calls::set_texture_stage_state)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::ValidateDevice", narrow pure(surfaces) device_calls::validate_device)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::ApplyStateBlock", narrow pure(surfaces) block_calls::apply_state_block)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::CaptureStateBlock", narrow pure(surfaces) block_calls::capture_state_block)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::DeleteStateBlock", narrow pure(surfaces) block_calls::delete_state_block)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::CreateStateBlock", narrow pure(surfaces) block_calls::create_state_block)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::Load", narrow step(surfaces) texture::DeviceLoad)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::LightEnable", narrow pure(surfaces) shading_calls::light_enable)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetLightEnable", narrow pure(surfaces) shading_calls::get_light_enable)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::SetClipPlane", narrow pure(surfaces) clip_status_calls::set_clip_plane)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetClipPlane", narrow pure(surfaces) clip_status_calls::get_clip_plane)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetInfo", narrow pure(surfaces) clip_status_calls::get_info)),
    ],
};

/// IDirect3DDevice。Direct3D 2 の装置。
pub static IDIRECT3DDEVICE: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DDevice",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DDevice::QueryInterface", narrow step(surfaces) interfaces::QueryDevice)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::Initialize", narrow pure(surfaces) matrix_calls::initialize_device_first)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::GetCaps", narrow pure(surfaces) early_calls::get_caps_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::SwapTextureHandles", narrow pure(surfaces) legacy_calls::swap_texture_handles)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::CreateExecuteBuffer", narrow step(surfaces) buffers::CreateExecuteBuffer)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::GetStats", narrow pure(surfaces) early_calls::get_stats_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::Execute", narrow step(surfaces) Paint<execute::Execute>)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::AddViewport", narrow pure(surfaces) unlink_viewports::add_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::DeleteViewport", narrow step(surfaces) unlink_viewports::DeleteViewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::NextViewport", narrow pure(surfaces) viewport_calls::next_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::Pick", narrow pure(surfaces) execute::pick)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::GetPickRecords", narrow pure(surfaces) pick_calls::get_pick_records)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::EnumTextureFormats", narrow step(surfaces) sake_ddraw_core::enumeration::Offered<sake_ddraw_core::enumeration::EnumTextureFormatsEarly>)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::CreateMatrix", narrow pure(surfaces) matrix_calls::create_matrix)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::SetMatrix", narrow pure(surfaces) matrix_calls::set_matrix)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::GetMatrix", narrow pure(surfaces) matrix_calls::get_matrix)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::DeleteMatrix", narrow pure(surfaces) matrix_calls::delete_matrix)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::BeginScene", narrow pure(surfaces) device_calls::begin_scene)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::EndScene", narrow pure(surfaces) device_calls::end_scene)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::GetDirect3D", narrow step(surfaces) face_query::GetDirect3d)),
    ],
};

/// IDirect3DDevice2。Direct3D 5 の装置。
pub static IDIRECT3DDEVICE2: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DDevice2",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::QueryInterface", narrow step(surfaces) interfaces::QueryDevice)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::GetCaps", narrow pure(surfaces) early_calls::get_caps_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::SwapTextureHandles", narrow pure(surfaces) legacy_calls::swap_texture_handles)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::GetStats", narrow pure(surfaces) early_calls::get_stats_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::AddViewport", narrow pure(surfaces) unlink_viewports::add_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::DeleteViewport", narrow step(surfaces) unlink_viewports::DeleteViewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::NextViewport", narrow pure(surfaces) viewport_calls::next_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::EnumTextureFormats", narrow step(surfaces) sake_ddraw_core::enumeration::Offered<sake_ddraw_core::enumeration::EnumTextureFormatsEarly>)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::BeginScene", narrow pure(surfaces) device_calls::begin_scene)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::EndScene", narrow pure(surfaces) device_calls::end_scene)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::GetDirect3D", narrow step(surfaces) face_query::GetDirect3d)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::SetCurrentViewport", narrow step(surfaces) unlink_viewports::SetCurrentViewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::GetCurrentViewport", narrow pure(surfaces) viewport_calls::get_current_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::SetRenderTarget", narrow step(surfaces) unlink_faces::SetRenderTarget)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::GetRenderTarget", narrow pure(surfaces) device_calls::get_render_target)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::Begin", narrow pure(surfaces) immediate::begin)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::BeginIndexed", narrow pure(surfaces) immediate::begin_indexed)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::Vertex", narrow pure(surfaces) immediate::vertex)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::Index", narrow pure(surfaces) immediate::index)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::End", narrow step(surfaces) Paint<immediate::End>)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::GetRenderState", narrow pure(surfaces) early_calls::get_render_state_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::SetRenderState", narrow pure(surfaces) sake_ddraw_core::device7::early::set_render_state_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::GetLightState", narrow pure(surfaces) early_calls::get_light_state)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::SetLightState", narrow pure(surfaces) early_calls::set_light_state)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::SetTransform", narrow pure(surfaces) device_calls::set_transform)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::GetTransform", narrow pure(surfaces) device_calls::get_transform)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::MultiplyTransform", narrow pure(surfaces) device_calls::multiply_transform)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::DrawPrimitive", narrow step(surfaces) Paint<early::DrawPrimitiveEarly>)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::DrawIndexedPrimitive", narrow step(surfaces) Paint<early::DrawIndexedPrimitiveEarly>)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::SetClipStatus", narrow pure(surfaces) clip_status_calls::set_clip_status)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::GetClipStatus", narrow pure(surfaces) clip_status_calls::get_clip_status)),
    ],
};

/// IDirect3DDevice3。Direct3D 6 の装置。
pub static IDIRECT3DDEVICE3: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DDevice3",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::QueryInterface", narrow step(surfaces) interfaces::QueryDevice)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::GetCaps", narrow pure(surfaces) early_calls::get_caps_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::GetStats", narrow pure(surfaces) early_calls::get_stats_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::AddViewport", narrow pure(surfaces) unlink_viewports::add_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::DeleteViewport", narrow step(surfaces) unlink_viewports::DeleteViewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::NextViewport", narrow pure(surfaces) viewport_calls::next_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::EnumTextureFormats", narrow step(surfaces) sake_ddraw_core::enumeration::Offered<sake_ddraw_core::enumeration::EnumTextureFormatsEarly>)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::BeginScene", narrow pure(surfaces) device_calls::begin_scene)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::EndScene", narrow pure(surfaces) device_calls::end_scene)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::GetDirect3D", narrow step(surfaces) face_query::GetDirect3d)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::SetCurrentViewport", narrow step(surfaces) unlink_viewports::SetCurrentViewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::GetCurrentViewport", narrow pure(surfaces) viewport_calls::get_current_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::SetRenderTarget", narrow step(surfaces) unlink_faces::SetRenderTarget)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::GetRenderTarget", narrow pure(surfaces) device_calls::get_render_target)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::Begin", narrow pure(surfaces) immediate::begin)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::BeginIndexed", narrow pure(surfaces) immediate::begin_indexed)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::Vertex", narrow pure(surfaces) immediate::vertex)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::Index", narrow pure(surfaces) immediate::index)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::End", narrow step(surfaces) Paint<immediate::End>)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::GetRenderState", narrow pure(surfaces) early_calls::get_render_state_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::SetRenderState", narrow pure(surfaces) sake_ddraw_core::device7::early::set_render_state_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::GetLightState", narrow pure(surfaces) early_calls::get_light_state)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::SetLightState", narrow pure(surfaces) early_calls::set_light_state)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::SetTransform", narrow pure(surfaces) device_calls::set_transform)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::GetTransform", narrow pure(surfaces) device_calls::get_transform)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::MultiplyTransform", narrow pure(surfaces) device_calls::multiply_transform)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::DrawPrimitive", narrow step(surfaces) Paint<early::DrawPrimitiveEarly>)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::DrawIndexedPrimitive", narrow step(surfaces) Paint<early::DrawIndexedPrimitiveEarly>)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::SetClipStatus", narrow pure(surfaces) clip_status_calls::set_clip_status)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::GetClipStatus", narrow pure(surfaces) clip_status_calls::get_clip_status)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::DrawPrimitiveStrided", narrow step(surfaces) Paint<early::DrawPrimitiveStridedEarly>)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::DrawIndexedPrimitiveStrided", narrow step(surfaces) Paint<early::DrawIndexedPrimitiveStridedEarly>)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::DrawPrimitiveVB", narrow step(surfaces) Paint<early::DrawPrimitiveVbEarly>)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::DrawIndexedPrimitiveVB", narrow step(surfaces) Paint<early::DrawIndexedPrimitiveVbEarly>)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::ComputeSphereVisibility", narrow pure(surfaces) sphere_calls::compute_sphere_visibility)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::GetTexture", narrow step(surfaces) face_calls::GetTexture)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::SetTexture", narrow step(surfaces) unlink_faces::SetTexture)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::GetTextureStageState", narrow pure(surfaces) shading_calls::get_texture_stage_state)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::SetTextureStageState", narrow pure(surfaces) shading_calls::set_texture_stage_state)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::ValidateDevice", narrow pure(surfaces) device_calls::validate_device)),
    ],
};
