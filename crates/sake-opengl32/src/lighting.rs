//! 光・材質・霧と、画素の値の表の関数。

use sake_gl::command::{Command, Given, calls};
use sake_gl::component::Component;
use sake_gl::maps::calls as maps;

use sake::win::api::{Api, api};
use sake::win::args::{GlEnum, GlInt};

use super::commands::Do;
use super::view::view;

/// 光と材質と霧の関数。
pub static APIS: [Api; 23] = [
    api!(Opengl32, "glGetPixelMapfv", narrow pure(view) maps::get_pixel_map::<f32>),
    api!(Opengl32, "glGetPixelMapuiv", narrow pure(view) maps::get_pixel_map::<u32>),
    api!(Opengl32, "glGetPixelMapusv", narrow pure(view) maps::get_pixel_map::<u16>),
    api!(Opengl32, "glPixelMapfv", narrow pure(view) maps::pixel_map::<f32>),
    api!(Opengl32, "glPixelMapuiv", narrow pure(view) maps::pixel_map::<u32>),
    api!(Opengl32, "glPixelMapusv", narrow pure(view) maps::pixel_map::<u16>),
    api!(Opengl32, "glColorMaterial", Do(|(GlEnum(face), GlEnum(color)): (GlEnum, GlEnum)| Command::ColorMaterial(face, color))),
    api!(Opengl32, "glFogf", Do(|(GlEnum(name), value): (GlEnum, f32)| Command::Fog(name, Given::One(value)))),
    api!(Opengl32, "glFogfv", narrow pure(view) calls::fog::<f32>),
    api!(Opengl32, "glFogi", Do(|(GlEnum(name), GlInt(value)): (GlEnum, GlInt)| Command::Fog(name, Given::One(value.number())))),
    api!(Opengl32, "glFogiv", narrow pure(view) calls::fog::<i32>),
    api!(Opengl32, "glLightModelf", Do(|(GlEnum(name), value): (GlEnum, f32)| Command::LightModel(name, Given::One(value)))),
    api!(Opengl32, "glLightModelfv", narrow pure(view) calls::light_model::<f32>),
    api!(Opengl32, "glLightModeli", Do(|(GlEnum(name), GlInt(value)): (GlEnum, GlInt)| Command::LightModel(name, Given::One(value.number())))),
    api!(Opengl32, "glLightModeliv", narrow pure(view) calls::light_model::<i32>),
    api!(Opengl32, "glLightf", Do(|(GlEnum(light), GlEnum(name), value): (GlEnum, GlEnum, f32)| Command::Light(light, name, Given::One(value)))),
    api!(Opengl32, "glLightfv", narrow pure(view) calls::light::<f32>),
    api!(Opengl32, "glLighti", Do(|(GlEnum(light), GlEnum(name), GlInt(value)): (GlEnum, GlEnum, GlInt)| Command::Light(light, name, Given::One(value.number())))),
    api!(Opengl32, "glLightiv", narrow pure(view) calls::light::<i32>),
    api!(Opengl32, "glMaterialf", Do(|(GlEnum(face), GlEnum(name), value): (GlEnum, GlEnum, f32)| Command::Material(face, name, Given::One(value)))),
    api!(Opengl32, "glMaterialfv", narrow pure(view) calls::material::<f32>),
    api!(Opengl32, "glMateriali", Do(|(GlEnum(face), GlEnum(name), GlInt(value)): (GlEnum, GlEnum, GlInt)| Command::Material(face, name, Given::One(value.number())))),
    api!(Opengl32, "glMaterialiv", narrow pure(view) calls::material::<i32>),
];
