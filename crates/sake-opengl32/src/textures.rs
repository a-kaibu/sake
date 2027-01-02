//! テクスチャの値の関数 (glTexParameter・glTexEnv・glTexGen・glTexCoord と、それぞれを読む関数)。

use sake_gl::command::calls as command;
use sake_gl::query::calls;
use sake_gl::setters::{coords, texels};

use sake::win::api::{Api, api};

use super::view::view;

/// テクスチャの値の関数。
pub static APIS: [Api; 55] = [
    api!(Opengl32, "glGetTexEnvfv", pure(view) calls::get_tex_env::<f32>),
    api!(Opengl32, "glGetTexEnviv", pure(view) calls::get_tex_env::<i32>),
    api!(Opengl32, "glGetTexGendv", pure(view) calls::get_tex_gen::<f64>),
    api!(Opengl32, "glGetTexGenfv", pure(view) calls::get_tex_gen::<f32>),
    api!(Opengl32, "glGetTexGeniv", pure(view) calls::get_tex_gen::<i32>),
    api!(Opengl32, "glGetTexLevelParameterfv", pure(view) calls::get_tex_level::<f32>),
    api!(Opengl32, "glGetTexLevelParameteriv", pure(view) calls::get_tex_level::<i32>),
    api!(Opengl32, "glGetTexParameterfv", pure(view) calls::get_tex_parameter::<f32>),
    api!(Opengl32, "glGetTexParameteriv", pure(view) calls::get_tex_parameter::<i32>),
    api!(Opengl32, "glTexCoord1d", pure(view) coords::tex_coord1::<f64>),
    api!(Opengl32, "glTexCoord1dv", pure(view) coords::tex_coord1_at::<f64>),
    api!(Opengl32, "glTexCoord1f", pure(view) coords::tex_coord1::<f32>),
    api!(Opengl32, "glTexCoord1fv", pure(view) coords::tex_coord1_at::<f32>),
    api!(Opengl32, "glTexCoord1i", pure(view) coords::tex_coord1::<i32>),
    api!(Opengl32, "glTexCoord1iv", pure(view) coords::tex_coord1_at::<i32>),
    api!(Opengl32, "glTexCoord1s", pure(view) coords::tex_coord1::<i16>),
    api!(Opengl32, "glTexCoord1sv", pure(view) coords::tex_coord1_at::<i16>),
    api!(Opengl32, "glTexCoord2d", pure(view) coords::tex_coord2::<f64>),
    api!(Opengl32, "glTexCoord2dv", pure(view) coords::tex_coord2_at::<f64>),
    api!(Opengl32, "glTexCoord2f", pure(view) coords::tex_coord2::<f32>),
    api!(Opengl32, "glTexCoord2fv", pure(view) coords::tex_coord2_at::<f32>),
    api!(Opengl32, "glTexCoord2i", pure(view) coords::tex_coord2::<i32>),
    api!(Opengl32, "glTexCoord2iv", pure(view) coords::tex_coord2_at::<i32>),
    api!(Opengl32, "glTexCoord2s", pure(view) coords::tex_coord2::<i16>),
    api!(Opengl32, "glTexCoord2sv", pure(view) coords::tex_coord2_at::<i16>),
    api!(Opengl32, "glTexCoord3d", pure(view) coords::tex_coord3::<f64>),
    api!(Opengl32, "glTexCoord3dv", pure(view) coords::tex_coord3_at::<f64>),
    api!(Opengl32, "glTexCoord3f", pure(view) coords::tex_coord3::<f32>),
    api!(Opengl32, "glTexCoord3fv", pure(view) coords::tex_coord3_at::<f32>),
    api!(Opengl32, "glTexCoord3i", pure(view) coords::tex_coord3::<i32>),
    api!(Opengl32, "glTexCoord3iv", pure(view) coords::tex_coord3_at::<i32>),
    api!(Opengl32, "glTexCoord3s", pure(view) coords::tex_coord3::<i16>),
    api!(Opengl32, "glTexCoord3sv", pure(view) coords::tex_coord3_at::<i16>),
    api!(Opengl32, "glTexCoord4d", pure(view) coords::tex_coord4::<f64>),
    api!(Opengl32, "glTexCoord4dv", pure(view) coords::tex_coord4_at::<f64>),
    api!(Opengl32, "glTexCoord4f", pure(view) coords::tex_coord4::<f32>),
    api!(Opengl32, "glTexCoord4fv", pure(view) coords::tex_coord4_at::<f32>),
    api!(Opengl32, "glTexCoord4i", pure(view) coords::tex_coord4::<i32>),
    api!(Opengl32, "glTexCoord4iv", pure(view) coords::tex_coord4_at::<i32>),
    api!(Opengl32, "glTexCoord4s", pure(view) coords::tex_coord4::<i16>),
    api!(Opengl32, "glTexCoord4sv", pure(view) coords::tex_coord4_at::<i16>),
    api!(Opengl32, "glTexEnvf", pure(view) texels::tex_env_single),
    api!(Opengl32, "glTexEnvfv", pure(view) command::tex_env::<f32>),
    api!(Opengl32, "glTexEnvi", pure(view) texels::tex_env_integer),
    api!(Opengl32, "glTexEnviv", pure(view) command::tex_env::<i32>),
    api!(Opengl32, "glTexGend", pure(view) texels::tex_gen_double),
    api!(Opengl32, "glTexGendv", pure(view) command::tex_gen::<f64>),
    api!(Opengl32, "glTexGenf", pure(view) texels::tex_gen_single),
    api!(Opengl32, "glTexGenfv", pure(view) command::tex_gen::<f32>),
    api!(Opengl32, "glTexGeni", pure(view) texels::tex_gen_integer),
    api!(Opengl32, "glTexGeniv", pure(view) command::tex_gen::<i32>),
    api!(Opengl32, "glTexParameterf", pure(view) texels::tex_parameter_single),
    api!(Opengl32, "glTexParameterfv", pure(view) command::tex_parameter::<f32>),
    api!(Opengl32, "glTexParameteri", pure(view) texels::tex_parameter_integer),
    api!(Opengl32, "glTexParameteriv", pure(view) command::tex_parameter::<i32>),
];
