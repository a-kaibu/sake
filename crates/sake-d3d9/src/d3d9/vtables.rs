//! Direct3D 9 のインターフェイスの仮想関数の表。
//!
//! 並びは DirectX 9 SDK の d3d9.h の宣言の順で、guest/d3d9.h と同じ (試験 com_vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

use super::chain::create_additional_swap_chain;
use sake_d3d9_core::common::reclaim::Releasing;
use sake_d3d9_core::d3d9::making::Creating;
use sake_d3d9_core::d3d9::buffers::{IndexBuffer, VertexBuffer, buffer_desc, buffer_type, index_buffer_desc, lock_buffer, unlock_buffer};
use sake_d3d9_core::d3d9::clear::clear;
use sake_d3d9_core::d3d9::plain::PlainSurface;
use sake_d3d9_core::d3d9::blit::surfaces::{color_fill, get_render_target_data, stretch_rect, update_surface};
use sake_d3d9_core::d3d9::blit::textures::update_texture;
use sake_d3d9_core::d3d9::locking::{add_dirty_cube_rect, add_dirty_rect, get_surface_desc, lock_cube, lock_surface, lock_texture, surface_type, unlock_cube, unlock_surface, unlock_texture};
use sake_d3d9_core::d3d9::locking::volume::{add_dirty_box, get_volume_desc, lock_texture_box, lock_volume, unlock_texture_box, unlock_volume};
use sake_d3d9_core::d3d9::level::{generate_mip_sub_levels, get_auto_gen_filter_type, get_lod, set_auto_gen_filter_type, set_lod};
use sake_d3d9_core::d3d9::targets::{DepthStencil, RenderTarget, SetDepthStencilSurface, SetRenderTarget, get_available_texture_mem, get_depth_stencil_surface};
use sake_d3d9_core::d3d9::setting::fixed::{LightEnable, Material, MultiplyTransform, SetLight, SetTransform, SetWords, get_light, get_light_enable, get_transform, get_words as get_state};
use sake_d3d9_core::d3d9::setting::pipeline::{CurrentPalette, Scissor, SetClipPlane, SetCurrentTexturePalette, SetNPatchMode, SetViewport, ViewportKey, get_clip_plane, get_clip_status, get_gamma_ramp, get_n_patch_mode, get_palette_entries, get_software_vertex_processing, set_clip_status, set_gamma_ramp, set_palette_entries, set_software_vertex_processing};
use sake_d3d9_core::d3d9::setting::bind::{SetIndices, SetStreamSource, SetStreamSourceFreq, SetTexture, get_indices, get_stream_source, get_stream_source_freq, get_texture};
use sake_d3d9_core::d3d9::setting::blocks::{Apply, Capture, CreateStateBlock, EndStateBlock, begin_state_block};
use sake_d3d9_core::d3d9::setting::shaders::{SetShader, get_shader};
use sake_d3d9_core::d3d9::declaration::calls::{CreateVertexDeclaration, get_declaration};
use sake_d3d9_core::d3d9::setting::constants::{PixelBools, PixelFloats, PixelInts, SetConstants, VertexBools, VertexFloats, VertexInts, get_constants};
use sake_d3d9_core::d3d9::setting::numbered::{SetRenderState, SetSamplerState, SetTextureStageState, get_render_state, get_sampler_state, get_texture_stage_state};
use sake_d3d9_core::d3d9::setting::vertex::{GetVertexDeclaration, SetFvf, SetVertexDeclaration, get_fvf};
use sake_d3d9_core::d3d9::setting::{begin_scene, end_scene};
use sake_d3d9_core::d3d9::resource::private::{FreePrivateData, SetPrivateData, get_private_data};
use sake_d3d9_core::d3d9::resource::{LetGo, add_ref, get_container, get_device, get_priority, get_volume_container, pre_load, query_interface, set_priority};
use sake_d3d9_core::d3d9::shader::calls::{CreateShader, get_function};
use super::device::create_device;
use super::reset::reset;
use super::draw::{draw_primitive, draw_primitive_up};
use super::factory::adapters;
use sake_d3d9_core::d3d9::factory::{check_depth_stencil_match, check_device_format, check_device_format_conversion, check_device_multi_sample_type, check_device_type, enum_adapter_modes, get_adapter_caps, get_adapter_count, get_adapter_display_mode, get_adapter_identifier, get_adapter_mode_count, get_adapter_monitor};
use super::indexed::{draw_indexed_primitive, draw_indexed_primitive_up};
use super::made::presenting;
use sake_d3d9_core::d3d9::showing::{FromChain, Present};
use super::made::{calling, issuing};
use sake_d3d9_core::d3d9::query::calls::{CreateQuery, get_query_data, get_query_data_size, get_query_device, get_query_type, issue};
use super::surface::{get_surface_dc, release_surface_dc};
use super::made::{planning, watching};
use sake_d3d9_core::d3d9::watching::{get_chain_display_mode, get_chain_raster_status, get_device_caps, get_display_mode, get_raster_status};
use sake_d3d9_core::d3d9::inquiry::{get_back_buffer, get_chain_back_buffer, get_chain_device, get_creation_parameters, get_direct3d, get_number_of_swap_chains, get_present_parameters, get_render_target, get_swap_chain, set_dialog_box_mode, show_cursor, test_cooperative_level};
use sake_d3d9_core::d3d9::leveling::{CubeSurface, Levelled, SurfaceLevel, VolumeSlice, get_level_count, get_level_desc, texture_type};
use sake_d3d9_core::d3d9::texturing::{CubeTexture, FlatTexture, Textured, VolumeTexture};
use sake_d3d9_core::d3d9::validator::calls::{Begin, End, Instruction, Told};
use sake::win::ole32::com::{Interface, Slot};

/// 表の一行。失われた装置の物の方法は、処理の前に [`super::reset::gate`] が答える。
macro_rules! api {
    (D3d9, $name:literal, pure($view:expr) $handler:expr) => {
        sake::win::api::Api {
            call: sake::win::api::Handler(|loans, win, env, call| match crate::d3d9::reset::gate(loans, win.core.process, $name, call.args)? {
                Some(answer) => Ok(sake::win::Reply::Return(answer)),
                None => sake::win::step::plain(|ctx, args| $handler($view(ctx), args), loans, (win, env), call),
            }),
            ..sake::win::api::api!(D3d9, $name, pure($view) $handler)
        }
    };
    (D3d9, $name:literal, step($view:expr) $operation:ty) => {
        sake::win::api::Api {
            call: sake::win::api::Handler(|loans, win, env, call| match crate::d3d9::reset::gate(loans, win.core.process, $name, call.args)? {
                Some(answer) => Ok(sake::win::Reply::Return(answer)),
                None => sake::win::step::begin::<_, $operation>($view, loans, (win, env), call),
            }),
            ..sake::win::api::api!(D3d9, $name, step($view) $operation)
        }
    };
    (D3d9, $name:literal, $handler:expr) => {
        sake::win::api::Api {
            call: sake::win::api::Handler(|loans, win, env, call| match crate::d3d9::reset::gate(loans, win.core.process, $name, call.args)? {
                Some(answer) => Ok(sake::win::Reply::Return(answer)),
                None => sake::win::ctx::dispatch($handler, loans, (win, env), call),
            }),
            ..sake::win::api::api!(D3d9, $name, $handler)
        }
    };
}

mod device;
mod textures;

pub use device::IDIRECT3DDEVICE9;
pub use textures::{IDIRECT3DCUBETEXTURE9, IDIRECT3DSURFACE9, IDIRECT3DTEXTURE9, IDIRECT3DVOLUME9, IDIRECT3DVOLUMETEXTURE9};

/// IDirect3D9。
pub static IDIRECT3D9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3D9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3D9::QueryInterface", pure(calling) query_interface)),
        Slot::Api(api!(D3d9, "IDirect3D9::AddRef", pure(calling) add_ref)),
        Slot::Api(api!(D3d9, "IDirect3D9::Release", step(calling) Releasing<LetGo>)),
        Slot::Missing("IDirect3D9::RegisterSoftwareDevice"),
        Slot::Api(api!(D3d9, "IDirect3D9::GetAdapterCount", pure(adapters) get_adapter_count)),
        Slot::Api(api!(D3d9, "IDirect3D9::GetAdapterIdentifier", pure(adapters) get_adapter_identifier)),
        Slot::Api(api!(D3d9, "IDirect3D9::GetAdapterModeCount", pure(adapters) get_adapter_mode_count)),
        Slot::Api(api!(D3d9, "IDirect3D9::EnumAdapterModes", pure(adapters) enum_adapter_modes)),
        Slot::Api(api!(D3d9, "IDirect3D9::GetAdapterDisplayMode", pure(adapters) get_adapter_display_mode)),
        Slot::Api(api!(D3d9, "IDirect3D9::CheckDeviceType", pure(adapters) check_device_type)),
        Slot::Api(api!(D3d9, "IDirect3D9::CheckDeviceFormat", pure(adapters) check_device_format)),
        Slot::Api(api!(D3d9, "IDirect3D9::CheckDeviceMultiSampleType", pure(adapters) check_device_multi_sample_type)),
        Slot::Api(api!(D3d9, "IDirect3D9::CheckDepthStencilMatch", pure(adapters) check_depth_stencil_match)),
        Slot::Api(api!(D3d9, "IDirect3D9::CheckDeviceFormatConversion", pure(adapters) check_device_format_conversion)),
        Slot::Api(api!(D3d9, "IDirect3D9::GetDeviceCaps", pure(adapters) get_adapter_caps)),
        Slot::Api(api!(D3d9, "IDirect3D9::GetAdapterMonitor", pure(adapters) get_adapter_monitor)),
        Slot::Api(api!(D3d9, "IDirect3D9::CreateDevice", create_device)),
    ],
};

/// IDirect3DVertexBuffer9。
pub static IDIRECT3DVERTEXBUFFER9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DVertexBuffer9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::QueryInterface", pure(calling) query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::AddRef", pure(calling) add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::Release", step(calling) Releasing<LetGo>)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::GetDevice", pure(calling) get_device)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::SetPrivateData", step(calling) Releasing<SetPrivateData>)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::GetPrivateData", pure(calling) get_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::FreePrivateData", step(calling) Releasing<FreePrivateData>)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::SetPriority", pure(calling) set_priority)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::GetPriority", pure(calling) get_priority)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::PreLoad", pure(calling) pre_load)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::GetType", pure(calling) buffer_type)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::Lock", pure(calling) lock_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::Unlock", pure(calling) unlock_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::GetDesc", pure(calling) buffer_desc)),
    ],
};

/// IDirect3DIndexBuffer9。
pub static IDIRECT3DINDEXBUFFER9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DIndexBuffer9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::QueryInterface", pure(calling) query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::AddRef", pure(calling) add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::Release", step(calling) Releasing<LetGo>)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::GetDevice", pure(calling) get_device)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::SetPrivateData", step(calling) Releasing<SetPrivateData>)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::GetPrivateData", pure(calling) get_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::FreePrivateData", step(calling) Releasing<FreePrivateData>)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::SetPriority", pure(calling) set_priority)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::GetPriority", pure(calling) get_priority)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::PreLoad", pure(calling) pre_load)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::GetType", pure(calling) buffer_type)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::Lock", pure(calling) lock_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::Unlock", pure(calling) unlock_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::GetDesc", pure(calling) index_buffer_desc)),
    ],
};

/// IDirect3DVertexDeclaration9。
pub static IDIRECT3DVERTEXDECLARATION9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DVertexDeclaration9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DVertexDeclaration9::QueryInterface", pure(calling) query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DVertexDeclaration9::AddRef", pure(calling) add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DVertexDeclaration9::Release", step(calling) Releasing<LetGo>)),
        Slot::Api(api!(D3d9, "IDirect3DVertexDeclaration9::GetDevice", pure(calling) get_device)),
        Slot::Api(api!(D3d9, "IDirect3DVertexDeclaration9::GetDeclaration", pure(calling) get_declaration)),
    ],
};

/// IDirect3DVertexShader9。
pub static IDIRECT3DVERTEXSHADER9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DVertexShader9",
    slots: &[
        Slot::Missing("IDirect3DVertexShader9::QueryInterface"),
        Slot::Api(api!(D3d9, "IDirect3DVertexShader9::AddRef", pure(calling) add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DVertexShader9::Release", step(calling) Releasing<LetGo>)),
        Slot::Api(api!(D3d9, "IDirect3DVertexShader9::GetDevice", pure(calling) get_device)),
        Slot::Api(api!(D3d9, "IDirect3DVertexShader9::GetFunction", pure(calling) get_function)),
    ],
};

/// IDirect3DPixelShader9。
pub static IDIRECT3DPIXELSHADER9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DPixelShader9",
    slots: &[
        Slot::Missing("IDirect3DPixelShader9::QueryInterface"),
        Slot::Api(api!(D3d9, "IDirect3DPixelShader9::AddRef", pure(calling) add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DPixelShader9::Release", step(calling) Releasing<LetGo>)),
        Slot::Api(api!(D3d9, "IDirect3DPixelShader9::GetDevice", pure(calling) get_device)),
        Slot::Api(api!(D3d9, "IDirect3DPixelShader9::GetFunction", pure(calling) get_function)),
    ],
};

/// IDirect3DSwapChain9。
pub static IDIRECT3DSWAPCHAIN9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DSwapChain9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::QueryInterface", pure(calling) query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::AddRef", pure(calling) add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::Release", step(calling) Releasing<LetGo>)),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::Present", step(presenting) Present<FromChain>)),
        Slot::Missing("IDirect3DSwapChain9::GetFrontBufferData"),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::GetBackBuffer", pure(calling) get_chain_back_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::GetRasterStatus", pure(watching) get_chain_raster_status)),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::GetDisplayMode", pure(watching) get_chain_display_mode)),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::GetDevice", pure(calling) get_chain_device)),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::GetPresentParameters", pure(calling) get_present_parameters)),
    ],
};

/// IDirect3DStateBlock9。
pub static IDIRECT3DSTATEBLOCK9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DStateBlock9",
    slots: &[
        Slot::Missing("IDirect3DStateBlock9::QueryInterface"),
        Slot::Api(api!(D3d9, "IDirect3DStateBlock9::AddRef", pure(calling) add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DStateBlock9::Release", step(calling) Releasing<LetGo>)),
        Slot::Api(api!(D3d9, "IDirect3DStateBlock9::GetDevice", pure(calling) get_device)),
        Slot::Api(api!(D3d9, "IDirect3DStateBlock9::Capture", step(calling) Releasing<Capture>)),
        Slot::Api(api!(D3d9, "IDirect3DStateBlock9::Apply", step(calling) Releasing<Apply>)),
    ],
};

/// IDirect3DShaderValidator9。
pub static IDIRECT3DSHADERVALIDATOR9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DShaderValidator9",
    slots: &[
        Slot::Missing("IDirect3DShaderValidator9::QueryInterface"),
        Slot::Api(api!(D3d9, "IDirect3DShaderValidator9::AddRef", pure(calling) add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DShaderValidator9::Release", step(calling) Releasing<LetGo>)),
        Slot::Api(api!(D3d9, "IDirect3DShaderValidator9::Begin", step(calling) Told<Begin>)),
        Slot::Api(api!(D3d9, "IDirect3DShaderValidator9::Instruction", step(calling) Told<Instruction>)),
        Slot::Api(api!(D3d9, "IDirect3DShaderValidator9::End", step(calling) Told<End>)),
    ],
};

/// IDirect3DQuery9。
pub static IDIRECT3DQUERY9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DQuery9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DQuery9::QueryInterface", pure(calling) query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DQuery9::AddRef", pure(calling) add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DQuery9::Release", step(calling) Releasing<LetGo>)),
        Slot::Api(api!(D3d9, "IDirect3DQuery9::GetDevice", pure(calling) get_query_device)),
        Slot::Api(api!(D3d9, "IDirect3DQuery9::GetType", pure(calling) get_query_type)),
        Slot::Api(api!(D3d9, "IDirect3DQuery9::GetDataSize", pure(calling) get_query_data_size)),
        Slot::Api(api!(D3d9, "IDirect3DQuery9::Issue", pure(issuing) issue)),
        Slot::Api(api!(D3d9, "IDirect3DQuery9::GetData", pure(calling) get_query_data)),
    ],
};

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 16] = [
    &IDIRECT3D9,
    &IDIRECT3DDEVICE9,
    &IDIRECT3DTEXTURE9,
    &IDIRECT3DCUBETEXTURE9,
    &IDIRECT3DSURFACE9,
    &IDIRECT3DVERTEXBUFFER9,
    &IDIRECT3DINDEXBUFFER9,
    &IDIRECT3DVERTEXDECLARATION9,
    &IDIRECT3DVERTEXSHADER9,
    &IDIRECT3DPIXELSHADER9,
    &IDIRECT3DVOLUMETEXTURE9,
    &IDIRECT3DVOLUME9,
    &IDIRECT3DSWAPCHAIN9,
    &IDIRECT3DSTATEBLOCK9,
    &IDIRECT3DSHADERVALIDATOR9,
    &IDIRECT3DQUERY9,
];
