//! 装置のシェーダーの番号 ([`sake_d3d9_core::d3d8::shader`])。

use sake_d3d9_core::d3d8::shader::shader_exists;
pub(super) use sake_d3d9_core::d3d8::shader::VertexShader;

use super::device::Device;
use super::state::Key;

impl Device {
    /// 状態 `key` の値 `handle` が、シェーダーの番号なら作ってあるか。
    ///
    /// # 契約
    /// - 後: [`shader_exists`] @test(sake::guests d3d8state::the_default_host_matches_windows)
    pub(super) fn shader_exists(&self, key: Key, handle: u32) -> bool {
        shader_exists(key, handle, &self.vertex_shaders, &self.pixel_shaders)
    }
}
