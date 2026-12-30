//! テクスチャと面の表。

use super::*;

/// IDirect3DTexture9。
pub static IDIRECT3DTEXTURE9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DTexture9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DTexture9::QueryInterface", pure(calling) query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::AddRef", pure(calling) add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::Release", step(calling) Releasing<LetGo>)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetDevice", pure(calling) get_device)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::SetPrivateData", step(calling) Releasing<SetPrivateData>)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetPrivateData", pure(calling) get_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::FreePrivateData", step(calling) Releasing<FreePrivateData>)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::SetPriority", pure(calling) set_priority)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetPriority", pure(calling) get_priority)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::PreLoad", pure(calling) pre_load)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetType", pure(calling) texture_type)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::SetLOD", pure(calling) set_lod)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetLOD", pure(calling) get_lod)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetLevelCount", pure(calling) get_level_count)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::SetAutoGenFilterType", pure(calling) set_auto_gen_filter_type)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetAutoGenFilterType", pure(calling) get_auto_gen_filter_type)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GenerateMipSubLevels", pure(calling) generate_mip_sub_levels)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetLevelDesc", pure(calling) get_level_desc)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetSurfaceLevel", step(calling) Levelled<SurfaceLevel>)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::LockRect", pure(calling) lock_texture)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::UnlockRect", pure(calling) unlock_texture)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::AddDirtyRect", pure(calling) add_dirty_rect)),
    ],
};

/// IDirect3DCubeTexture9。
pub static IDIRECT3DCUBETEXTURE9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DCubeTexture9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::QueryInterface", pure(calling) query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::AddRef", pure(calling) add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::Release", step(calling) Releasing<LetGo>)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::GetDevice", pure(calling) get_device)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::SetPrivateData", step(calling) Releasing<SetPrivateData>)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::GetPrivateData", pure(calling) get_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::FreePrivateData", step(calling) Releasing<FreePrivateData>)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::SetPriority", pure(calling) set_priority)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::GetPriority", pure(calling) get_priority)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::PreLoad", pure(calling) pre_load)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::GetType", pure(calling) texture_type)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::SetLOD", pure(calling) set_lod)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::GetLOD", pure(calling) get_lod)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::GetLevelCount", pure(calling) get_level_count)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::SetAutoGenFilterType", pure(calling) set_auto_gen_filter_type)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::GetAutoGenFilterType", pure(calling) get_auto_gen_filter_type)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::GenerateMipSubLevels", pure(calling) generate_mip_sub_levels)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::GetLevelDesc", pure(calling) get_level_desc)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::GetCubeMapSurface", step(calling) Levelled<CubeSurface>)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::LockRect", pure(calling) lock_cube)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::UnlockRect", pure(calling) unlock_cube)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::AddDirtyRect", pure(calling) add_dirty_cube_rect)),
    ],
};

/// IDirect3DVolumeTexture9。
pub static IDIRECT3DVOLUMETEXTURE9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DVolumeTexture9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::QueryInterface", pure(calling) query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::AddRef", pure(calling) add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::Release", step(calling) Releasing<LetGo>)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::GetDevice", pure(calling) get_device)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::SetPrivateData", step(calling) Releasing<SetPrivateData>)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::GetPrivateData", pure(calling) get_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::FreePrivateData", step(calling) Releasing<FreePrivateData>)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::SetPriority", pure(calling) set_priority)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::GetPriority", pure(calling) get_priority)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::PreLoad", pure(calling) pre_load)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::GetType", pure(calling) texture_type)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::SetLOD", pure(calling) set_lod)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::GetLOD", pure(calling) get_lod)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::GetLevelCount", pure(calling) get_level_count)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::SetAutoGenFilterType", pure(calling) set_auto_gen_filter_type)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::GetAutoGenFilterType", pure(calling) get_auto_gen_filter_type)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::GenerateMipSubLevels", pure(calling) generate_mip_sub_levels)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::GetLevelDesc", pure(calling) get_level_desc)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::GetVolumeLevel", step(calling) Levelled<VolumeSlice>)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::LockBox", pure(calling) lock_texture_box)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::UnlockBox", pure(calling) unlock_texture_box)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::AddDirtyBox", pure(calling) add_dirty_box)),
    ],
};

/// IDirect3DVolume9。
pub static IDIRECT3DVOLUME9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DVolume9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DVolume9::QueryInterface", pure(calling) query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DVolume9::AddRef", pure(calling) add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DVolume9::Release", step(calling) Releasing<LetGo>)),
        Slot::Api(api!(D3d9, "IDirect3DVolume9::GetDevice", pure(calling) get_device)),
        Slot::Api(api!(D3d9, "IDirect3DVolume9::SetPrivateData", step(calling) Releasing<SetPrivateData>)),
        Slot::Api(api!(D3d9, "IDirect3DVolume9::GetPrivateData", pure(calling) get_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DVolume9::FreePrivateData", step(calling) Releasing<FreePrivateData>)),
        Slot::Api(api!(D3d9, "IDirect3DVolume9::GetContainer", pure(calling) get_volume_container)),
        Slot::Api(api!(D3d9, "IDirect3DVolume9::GetDesc", pure(calling) get_volume_desc)),
        Slot::Api(api!(D3d9, "IDirect3DVolume9::LockBox", pure(calling) lock_volume)),
        Slot::Api(api!(D3d9, "IDirect3DVolume9::UnlockBox", pure(calling) unlock_volume)),
    ],
};

/// IDirect3DSurface9。
pub static IDIRECT3DSURFACE9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DSurface9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DSurface9::QueryInterface", pure(calling) query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::AddRef", pure(calling) add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::Release", step(calling) Releasing<LetGo>)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetDevice", pure(calling) get_device)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::SetPrivateData", step(calling) Releasing<SetPrivateData>)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetPrivateData", pure(calling) get_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::FreePrivateData", step(calling) Releasing<FreePrivateData>)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::SetPriority", pure(calling) set_priority)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetPriority", pure(calling) get_priority)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::PreLoad", pure(calling) pre_load)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetType", pure(calling) surface_type)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetContainer", pure(calling) get_container)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetDesc", pure(calling) get_surface_desc)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::LockRect", pure(calling) lock_surface)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::UnlockRect", pure(calling) unlock_surface)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetDC", step(calling) GetSurfaceDc)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::ReleaseDC", step(calling) ReleaseSurfaceDc)),
    ],
};
