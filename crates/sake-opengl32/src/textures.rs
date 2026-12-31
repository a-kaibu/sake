//! テクスチャの値の関数 (glTexParameter・glTexEnv・glTexGen・glTexCoord と、それぞれを読む関数)。

use sake_gl::command::calls as command;
use sake_gl::query::calls;
use sake_gl::setters::{coords, texels};

use sake::win::api::{Api, api};

use super::view::view;

/// テクスチャの値の関数。
pub static APIS: [Api; 55] = [
    api!(Opengl32, "glGetTexEnvfv", narrow pure(view) calls::get_tex_env::<f32>),
    api!(Opengl32, "glGetTexEnviv", narrow pure(view) calls::get_tex_env::<i32>),
    api!(Opengl32, "glGetTexGendv", narrow pure(view) calls::get_tex_gen::<f64>),
    api!(Opengl32, "glGetTexGenfv", narrow pure(view) calls::get_tex_gen::<f32>),
    api!(Opengl32, "glGetTexGeniv", narrow pure(view) calls::get_tex_gen::<i32>),
    api!(Opengl32, "glGetTexLevelParameterfv", narrow pure(view) calls::get_tex_level::<f32>),
    api!(Opengl32, "glGetTexLevelParameteriv", narrow pure(view) calls::get_tex_level::<i32>),
    api!(Opengl32, "glGetTexParameterfv", narrow pure(view) calls::get_tex_parameter::<f32>),
    api!(Opengl32, "glGetTexParameteriv", narrow pure(view) calls::get_tex_parameter::<i32>),
    api!(Opengl32, "glTexCoord1d", narrow pure(view) coords::tex_coord1::<f64>),
    api!(Opengl32, "glTexCoord1dv", narrow pure(view) coords::tex_coord1_at::<f64>),
    api!(Opengl32, "glTexCoord1f", narrow pure(view) coords::tex_coord1::<f32>),
    api!(Opengl32, "glTexCoord1fv", narrow pure(view) coords::tex_coord1_at::<f32>),
    api!(Opengl32, "glTexCoord1i", narrow pure(view) coords::tex_coord1::<i32>),
    api!(Opengl32, "glTexCoord1iv", narrow pure(view) coords::tex_coord1_at::<i32>),
    api!(Opengl32, "glTexCoord1s", narrow pure(view) coords::tex_coord1::<i16>),
    api!(Opengl32, "glTexCoord1sv", narrow pure(view) coords::tex_coord1_at::<i16>),
    api!(Opengl32, "glTexCoord2d", narrow pure(view) coords::tex_coord2::<f64>),
    api!(Opengl32, "glTexCoord2dv", narrow pure(view) coords::tex_coord2_at::<f64>),
    api!(Opengl32, "glTexCoord2f", narrow pure(view) coords::tex_coord2::<f32>),
    api!(Opengl32, "glTexCoord2fv", narrow pure(view) coords::tex_coord2_at::<f32>),
    api!(Opengl32, "glTexCoord2i", narrow pure(view) coords::tex_coord2::<i32>),
    api!(Opengl32, "glTexCoord2iv", narrow pure(view) coords::tex_coord2_at::<i32>),
    api!(Opengl32, "glTexCoord2s", narrow pure(view) coords::tex_coord2::<i16>),
    api!(Opengl32, "glTexCoord2sv", narrow pure(view) coords::tex_coord2_at::<i16>),
    api!(Opengl32, "glTexCoord3d", narrow pure(view) coords::tex_coord3::<f64>),
    api!(Opengl32, "glTexCoord3dv", narrow pure(view) coords::tex_coord3_at::<f64>),
    api!(Opengl32, "glTexCoord3f", narrow pure(view) coords::tex_coord3::<f32>),
    api!(Opengl32, "glTexCoord3fv", narrow pure(view) coords::tex_coord3_at::<f32>),
    api!(Opengl32, "glTexCoord3i", narrow pure(view) coords::tex_coord3::<i32>),
    api!(Opengl32, "glTexCoord3iv", narrow pure(view) coords::tex_coord3_at::<i32>),
    api!(Opengl32, "glTexCoord3s", narrow pure(view) coords::tex_coord3::<i16>),
    api!(Opengl32, "glTexCoord3sv", narrow pure(view) coords::tex_coord3_at::<i16>),
    api!(Opengl32, "glTexCoord4d", narrow pure(view) coords::tex_coord4::<f64>),
    api!(Opengl32, "glTexCoord4dv", narrow pure(view) coords::tex_coord4_at::<f64>),
    api!(Opengl32, "glTexCoord4f", narrow pure(view) coords::tex_coord4::<f32>),
    api!(Opengl32, "glTexCoord4fv", narrow pure(view) coords::tex_coord4_at::<f32>),
    api!(Opengl32, "glTexCoord4i", narrow pure(view) coords::tex_coord4::<i32>),
    api!(Opengl32, "glTexCoord4iv", narrow pure(view) coords::tex_coord4_at::<i32>),
    api!(Opengl32, "glTexCoord4s", narrow pure(view) coords::tex_coord4::<i16>),
    api!(Opengl32, "glTexCoord4sv", narrow pure(view) coords::tex_coord4_at::<i16>),
    api!(Opengl32, "glTexEnvf", narrow pure(view) texels::tex_env_single),
    api!(Opengl32, "glTexEnvfv", narrow pure(view) command::tex_env::<f32>),
    api!(Opengl32, "glTexEnvi", narrow pure(view) texels::tex_env_integer),
    api!(Opengl32, "glTexEnviv", narrow pure(view) command::tex_env::<i32>),
    api!(Opengl32, "glTexGend", narrow pure(view) texels::tex_gen_double),
    api!(Opengl32, "glTexGendv", narrow pure(view) command::tex_gen::<f64>),
    api!(Opengl32, "glTexGenf", narrow pure(view) texels::tex_gen_single),
    api!(Opengl32, "glTexGenfv", narrow pure(view) command::tex_gen::<f32>),
    api!(Opengl32, "glTexGeni", narrow pure(view) texels::tex_gen_integer),
    api!(Opengl32, "glTexGeniv", narrow pure(view) command::tex_gen::<i32>),
    api!(Opengl32, "glTexParameterf", narrow pure(view) texels::tex_parameter_single),
    api!(Opengl32, "glTexParameterfv", narrow pure(view) command::tex_parameter::<f32>),
    api!(Opengl32, "glTexParameteri", narrow pure(view) texels::tex_parameter_integer),
    api!(Opengl32, "glTexParameteriv", narrow pure(view) command::tex_parameter::<i32>),
];
