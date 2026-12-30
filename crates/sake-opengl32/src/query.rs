//! 文脈の状態を読む関数 (glGet・glIsEnabled・glGetError・glGetString など)。

use sake_gl::query::calls;
use sake_gl::driver::fitted::{Fitted, GetState};
use sake_gl::driver::address::GetString;

use sake::win::api::{Api, api};

use super::view::view;
use super::Opengl32;
use super::contexts::wgl;

/// 状態を読む関数。
pub static APIS: [Api; 12] = [
    api!(Opengl32, "glGetBooleanv", narrow step(wgl) Fitted<GetState<u8>>),
    api!(Opengl32, "glGetClipPlane", narrow pure(view) calls::get_clip_plane),
    api!(Opengl32, "glGetDoublev", narrow step(wgl) Fitted<GetState<f64>>),
    api!(Opengl32, "glGetError", narrow pure(view) calls::get_error),
    api!(Opengl32, "glGetFloatv", narrow step(wgl) Fitted<GetState<f32>>),
    api!(Opengl32, "glGetIntegerv", narrow step(wgl) Fitted<GetState<i32>>),
    api!(Opengl32, "glGetLightfv", narrow pure(view) calls::get_light::<f32>),
    api!(Opengl32, "glGetLightiv", narrow pure(view) calls::get_light::<i32>),
    api!(Opengl32, "glGetMaterialfv", narrow pure(view) calls::get_material::<f32>),
    api!(Opengl32, "glGetMaterialiv", narrow pure(view) calls::get_material::<i32>),
    api!(Opengl32, "glGetString", narrow step(wgl) GetString),
    api!(Opengl32, "glIsEnabled", narrow pure(view) calls::is_enabled),
];
