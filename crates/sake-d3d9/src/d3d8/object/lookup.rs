//! 番号から、装置とその持つ物を引く。

use super::*;

impl D3d8 {
    /// 番地 `this` のオブジェクトを変えるもの。
    ///
    /// # 契約
    /// - 拒む: オブジェクトでなければ `api` の `End`
    /// - 後: オブジェクトの状態 @test(sake::guests d3d8init::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Object, End>)]
    pub(in crate::d3d8) fn object_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Object, End> {
        self.objects.get_mut(&this).ok_or(unsupported(api, D3d8Case::NotDirect3dObject))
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
}
