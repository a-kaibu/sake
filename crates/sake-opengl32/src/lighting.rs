//! 光・材質・霧と、画素の値の表の関数。

use sake_gl::command::calls;
use sake_gl::maps::calls as maps;
use sake_gl::setters::lighting;

use sake::win::api::{Api, api};

use super::view::view;

/// 光と材質と霧の関数。
pub static APIS: [Api; 23] = [
    api!(Opengl32, "glGetPixelMapfv", pure(view) maps::get_pixel_map::<f32>),
    api!(Opengl32, "glGetPixelMapuiv", pure(view) maps::get_pixel_map::<u32>),
    api!(Opengl32, "glGetPixelMapusv", pure(view) maps::get_pixel_map::<u16>),
    api!(Opengl32, "glPixelMapfv", pure(view) maps::pixel_map::<f32>),
    api!(Opengl32, "glPixelMapuiv", pure(view) maps::pixel_map::<u32>),
    api!(Opengl32, "glPixelMapusv", pure(view) maps::pixel_map::<u16>),
    api!(Opengl32, "glColorMaterial", pure(view) lighting::color_material),
    api!(Opengl32, "glFogf", pure(view) lighting::fog_single),
    api!(Opengl32, "glFogfv", pure(view) calls::fog::<f32>),
    api!(Opengl32, "glFogi", pure(view) lighting::fog_integer),
    api!(Opengl32, "glFogiv", pure(view) calls::fog::<i32>),
    api!(Opengl32, "glLightModelf", pure(view) lighting::light_model_single),
    api!(Opengl32, "glLightModelfv", pure(view) calls::light_model::<f32>),
    api!(Opengl32, "glLightModeli", pure(view) lighting::light_model_integer),
    api!(Opengl32, "glLightModeliv", pure(view) calls::light_model::<i32>),
    api!(Opengl32, "glLightf", pure(view) lighting::light_single),
    api!(Opengl32, "glLightfv", pure(view) calls::light::<f32>),
    api!(Opengl32, "glLighti", pure(view) lighting::light_integer),
    api!(Opengl32, "glLightiv", pure(view) calls::light::<i32>),
    api!(Opengl32, "glMaterialf", pure(view) lighting::material_single),
    api!(Opengl32, "glMaterialfv", pure(view) calls::material::<f32>),
    api!(Opengl32, "glMateriali", pure(view) lighting::material_integer),
    api!(Opengl32, "glMaterialiv", pure(view) calls::material::<i32>),
];
