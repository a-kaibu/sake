//! テクスチャの名前の関数 (glGenTextures・glDeleteTextures・glAreTexturesResident など)。

use sake_gl::setters::texels;
use sake_gl::texture::calls;

use sake::win::api::{Api, api};

use super::view::view;

/// テクスチャの名前の関数。
pub static APIS: [Api; 6] = [
    api!(Opengl32, "glAreTexturesResident", pure(view) calls::are_textures_resident),
    api!(Opengl32, "glBindTexture", pure(view) texels::bind_texture),
    api!(Opengl32, "glDeleteTextures", pure(view) calls::delete_textures),
    api!(Opengl32, "glGenTextures", pure(view) calls::gen_textures),
    api!(Opengl32, "glIsTexture", pure(view) calls::is_texture),
    api!(Opengl32, "glPrioritizeTextures", pure(view) calls::prioritize_textures),
];

