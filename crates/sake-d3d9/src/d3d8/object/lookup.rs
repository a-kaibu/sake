//! 番号から、装置とその持つ物を引く。

use super::*;

impl D3d8 {
    /// 番地 `this` のオブジェクト。
    ///
    /// # 契約
    /// - 拒む: オブジェクトでなければ `api` の `End`
    /// - 後: オブジェクトの状態 @test(sake::guests d3d8init::the_default_host_matches_windows)
    pub(in crate::d3d8) fn object(&self, api: &'static str, this: u32) -> Result<&Object, End> {
        self.objects.get(&this).ok_or(unsupported(api, D3d8Case::NotDirect3dObject))
    }

    /// 番地 `this` のオブジェクトを変えるもの。
    ///
    /// # 契約
    /// - 拒む: オブジェクトでなければ `api` の `End`
    /// - 後: オブジェクトの状態 @test(sake::guests d3d8init::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Object, End>)]
    pub(in crate::d3d8) fn object_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Object, End> {
        self.objects.get_mut(&this).ok_or(unsupported(api, D3d8Case::NotDirect3dObject))
    }

    /// `this` が IDirect3D8 であることを確かめる。
    ///
    /// # 契約
    /// - 拒む: IDirect3D8 でなければ `api` の `End`
    /// - 後: `this` は IDirect3D8 @test(sake::guests d3d8caps::the_default_host_matches_windows)
    pub(in crate::d3d8) fn factory(&self, api: &'static str, this: u32) -> Result<(), End> {
        if matches!(self.object(api, this)?.kind, Kind::Factory) { Ok(()) } else { Err(unsupported(api, D3d8Case::NotDirect3dObject)) }
    }

    /// IDirect3DDevice8 `this`。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice8 でなければ `api` の `End`
    /// - 後: 装置の状態 @test(sake::guests d3d8init::the_default_host_matches_windows)
    pub(in crate::d3d8) fn device(&self, api: &'static str, this: u32) -> Result<&Device, End> {
        let Kind::Device(device) = &self.object(api, this)?.kind else {
            return Err(unsupported(api, D3d8Case::NotDirect3dObject));
        };
        Ok(device)
    }

    /// IDirect3DDevice8 `this` を変えるもの。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice8 でなければ `api` の `End`
    /// - 後: 装置の状態 @test(sake::guests d3d8init::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Device, End>)]
    pub(in crate::d3d8) fn device_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Device, End> {
        let Kind::Device(device) = &mut self.object_mut(api, this)?.kind else {
            return Err(unsupported(api, D3d8Case::NotDirect3dObject));
        };
        Ok(device)
    }

    /// テクスチャ `this` を変えるもの。
    ///
    /// # 契約
    /// - 拒む: テクスチャでなければ `api` の `End`
    /// - 後: テクスチャの状態 @test(sake::guests d3d8init::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Texture, End>)]
    pub(in crate::d3d8) fn texture_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Texture, End> {
        let Kind::Texture(texture) = &mut self.object_mut(api, this)?.kind else {
            return Err(unsupported(api, D3d8Case::NotDirect3dObject));
        };
        Ok(texture)
    }

    /// 装置 `device` を持ち主とする、参照のある物が条件 `lost` を満たすか。
    ///
    /// # 契約
    /// - 後: 一つでも満たせば真 @test(sake::guests d3d8init::the_default_host_matches_windows)
    pub(in crate::d3d8) fn any_held(&self, device: u32, lost: fn(&Kind) -> bool) -> bool {
        self.objects.values().any(|object| object.owner == Some(device) && object.is_held() && lost(&object.kind))
    }
}
