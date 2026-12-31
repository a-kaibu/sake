//! 光・材質・霧と、画素の値の表の関数。

use sake_gl::command::calls;
use sake_gl::maps::calls as maps;
use sake_gl::setters::lighting;

use sake::win::api::{Api, api};

use super::view::view;

/// 光と材質と霧の関数。
pub static APIS: [Api; 23] = [
    api!(Opengl32, "glGetPixelMapfv", narrow pure(view) maps::get_pixel_map::<f32>),
    api!(Opengl32, "glGetPixelMapuiv", narrow pure(view) maps::get_pixel_map::<u32>),
    api!(Opengl32, "glGetPixelMapusv", narrow pure(view) maps::get_pixel_map::<u16>),
    api!(Opengl32, "glPixelMapfv", narrow pure(view) maps::pixel_map::<f32>),
    api!(Opengl32, "glPixelMapuiv", narrow pure(view) maps::pixel_map::<u32>),
    api!(Opengl32, "glPixelMapusv", narrow pure(view) maps::pixel_map::<u16>),
    api!(Opengl32, "glColorMaterial", narrow pure(view) lighting::color_material),
    api!(Opengl32, "glFogf", narrow pure(view) lighting::fog_single),
    api!(Opengl32, "glFogfv", narrow pure(view) calls::fog::<f32>),
    api!(Opengl32, "glFogi", narrow pure(view) lighting::fog_integer),
    api!(Opengl32, "glFogiv", narrow pure(view) calls::fog::<i32>),
    api!(Opengl32, "glLightModelf", narrow pure(view) lighting::light_model_single),
    api!(Opengl32, "glLightModelfv", narrow pure(view) calls::light_model::<f32>),
    api!(Opengl32, "glLightModeli", narrow pure(view) lighting::light_model_integer),
    api!(Opengl32, "glLightModeliv", narrow pure(view) calls::light_model::<i32>),
    api!(Opengl32, "glLightf", narrow pure(view) lighting::light_single),
    api!(Opengl32, "glLightfv", narrow pure(view) calls::light::<f32>),
    api!(Opengl32, "glLighti", narrow pure(view) lighting::light_integer),
    api!(Opengl32, "glLightiv", narrow pure(view) calls::light::<i32>),
    api!(Opengl32, "glMaterialf", narrow pure(view) lighting::material_single),
    api!(Opengl32, "glMaterialfv", narrow pure(view) calls::material::<f32>),
    api!(Opengl32, "glMateriali", narrow pure(view) lighting::material_integer),
    api!(Opengl32, "glMaterialiv", narrow pure(view) calls::material::<i32>),
];
