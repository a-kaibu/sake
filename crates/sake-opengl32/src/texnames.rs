//! テクスチャの名前の関数 (glGenTextures・glDeleteTextures・glAreTexturesResident など)。

use sake_gl::texture::calls;
use sake_gl::command::Command;

use sake::win::api::{Api, api};
use sake::win::args::GlEnum;

use super::commands::Do;
use super::view::view;

/// テクスチャの名前の関数。
pub static APIS: [Api; 6] = [
    api!(Opengl32, "glAreTexturesResident", narrow pure(view) calls::are_textures_resident),
    api!(Opengl32, "glBindTexture", Do(|(GlEnum(target), GlEnum(name)): (GlEnum, GlEnum)| Command::BindTexture(target, name))),
    api!(Opengl32, "glDeleteTextures", narrow pure(view) calls::delete_textures),
    api!(Opengl32, "glGenTextures", narrow pure(view) calls::gen_textures),
    api!(Opengl32, "glIsTexture", narrow pure(view) calls::is_texture),
    api!(Opengl32, "glPrioritizeTextures", narrow pure(view) calls::prioritize_textures),
];

