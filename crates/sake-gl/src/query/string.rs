//! glGetString の名前と文字列。

use crate::names::gl_enum;

gl_enum! {
    /// 実装の文字列の名前 (glGetString)。
    GlString {
        /// 作り手。
        Vendor = 0x1f00,
        /// 実装の名前。
        Renderer = 0x1f01,
        /// 版。
        Version = 0x1f02,
        /// 拡張。
        Extensions = 0x1f03,
    }
}

/// ドライバーのある機械の拡張の名前。glGetString はこれを一つに、glGetStringi は一つずつ答える。
pub const DRIVER_EXTENSIONS: &str = "GL_WIN_swap_hint GL_EXT_bgra GL_EXT_paletted_texture GL_ARB_vertex_buffer_object";

impl GlString {
    /// 文字列 (終わりの 0 は含まない)。
    ///
    /// # 契約
    /// - 後: 3D の装置の無い機械の opengl32 の文字列 @test(sake::guests glstate::the_default_host_matches_windows)
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            GlString::Vendor => "Microsoft Corporation",
            GlString::Renderer => "GDI Generic",
            GlString::Version => "1.1.0",
            GlString::Extensions => "GL_WIN_swap_hint GL_EXT_bgra GL_EXT_paletted_texture",
        }
    }
}
