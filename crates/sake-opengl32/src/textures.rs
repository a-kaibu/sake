//! テクスチャの値の関数 (glTexParameter・glTexEnv・glTexGen・glTexCoord と、それぞれを読む関数)。

use sake_gl::query::calls;
use sake_gl::command::layout::Shape;
use sake_gl::command::{Command, Given};
use sake_gl::command::calls as command;
use sake_gl::component::Component;

use sake::win::api::{Api, api};
use sake::win::args::{GlEnum, GlInt};
use sake::win::ctx::Then;

use super::commands::{Backward, Behind, Do};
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
    api!(Opengl32, "glTexCoord1d", Do(|given: [f64; 1]| coords(&given))),
    api!(Opengl32, "glTexCoord1dv", Behind(|given: [f64; 1]| coords(&given))),
    api!(Opengl32, "glTexCoord1f", Do(|given: [f32; 1]| coords(&given))),
    api!(Opengl32, "glTexCoord1fv", Behind(|given: [f32; 1]| coords(&given))),
    api!(Opengl32, "glTexCoord1i", Do(|given: [i32; 1]| coords(&given))),
    api!(Opengl32, "glTexCoord1iv", Behind(|given: [i32; 1]| coords(&given))),
    api!(Opengl32, "glTexCoord1s", Do(|given: [i16; 1]| coords(&given))),
    api!(Opengl32, "glTexCoord1sv", Behind(|given: [i16; 1]| coords(&given))),
    api!(Opengl32, "glTexCoord2d", Do(|given: [f64; 2]| coords(&given))),
    api!(Opengl32, "glTexCoord2dv", Backward(|given: [f64; 2]| coords(&given))),
    api!(Opengl32, "glTexCoord2f", Do(|given: [f32; 2]| coords(&given))),
    api!(Opengl32, "glTexCoord2fv", Backward(|given: [f32; 2]| coords(&given))),
    api!(Opengl32, "glTexCoord2i", Do(|given: [i32; 2]| coords(&given))),
    api!(Opengl32, "glTexCoord2iv", Backward(|given: [i32; 2]| coords(&given))),
    api!(Opengl32, "glTexCoord2s", Do(|given: [i16; 2]| coords(&given))),
    api!(Opengl32, "glTexCoord2sv", Backward(|given: [i16; 2]| coords(&given))),
    api!(Opengl32, "glTexCoord3d", Do(|given: [f64; 3]| coords(&given))),
    api!(Opengl32, "glTexCoord3dv", Backward(|given: [f64; 3]| coords(&given))),
    api!(Opengl32, "glTexCoord3f", Do(|given: [f32; 3]| coords(&given))),
    api!(Opengl32, "glTexCoord3fv", Backward(|given: [f32; 3]| coords(&given))),
    api!(Opengl32, "glTexCoord3i", Do(|given: [i32; 3]| coords(&given))),
    api!(Opengl32, "glTexCoord3iv", Backward(|given: [i32; 3]| coords(&given))),
    api!(Opengl32, "glTexCoord3s", Do(|given: [i16; 3]| coords(&given))),
    api!(Opengl32, "glTexCoord3sv", Backward(|given: [i16; 3]| coords(&given))),
    api!(Opengl32, "glTexCoord4d", Do(|given: [f64; 4]| coords(&given))),
    api!(Opengl32, "glTexCoord4dv", Backward(|given: [f64; 4]| coords(&given))),
    api!(Opengl32, "glTexCoord4f", Do(|given: [f32; 4]| coords(&given))),
    api!(Opengl32, "glTexCoord4fv", Backward(|given: [f32; 4]| coords(&given))),
    api!(Opengl32, "glTexCoord4i", Do(|given: [i32; 4]| coords(&given))),
    api!(Opengl32, "glTexCoord4iv", Backward(|given: [i32; 4]| coords(&given))),
    api!(Opengl32, "glTexCoord4s", Do(|given: [i16; 4]| coords(&given))),
    api!(Opengl32, "glTexCoord4sv", Backward(|given: [i16; 4]| coords(&given))),
    api!(Opengl32, "glTexEnvf", Do(|(GlEnum(target), GlEnum(name), value): (GlEnum, GlEnum, f32)| Command::TexEnv(target, name, one(Shape::of_env(name), value)))),
    api!(Opengl32, "glTexEnvfv", narrow pure(view) command::tex_env::<f32>),
    api!(Opengl32, "glTexEnvi", Do(|(GlEnum(target), GlEnum(name), GlInt(value)): (GlEnum, GlEnum, GlInt)| Command::TexEnv(target, name, one(Shape::of_env(name), value)))),
    api!(Opengl32, "glTexEnviv", narrow pure(view) command::tex_env::<i32>),
    api!(Opengl32, "glTexGend", Do(|Then((GlEnum(axis), GlEnum(name)), [value]): Then<(GlEnum, GlEnum), [f64; 1]>| Command::TexGen(axis, name, one(Shape::of_gen(name), value)))),
    api!(Opengl32, "glTexGendv", narrow pure(view) command::tex_gen::<f64>),
    api!(Opengl32, "glTexGenf", Do(|(GlEnum(axis), GlEnum(name), value): (GlEnum, GlEnum, f32)| Command::TexGen(axis, name, one(Shape::of_gen(name), value)))),
    api!(Opengl32, "glTexGenfv", narrow pure(view) command::tex_gen::<f32>),
    api!(Opengl32, "glTexGeni", Do(|(GlEnum(axis), GlEnum(name), GlInt(value)): (GlEnum, GlEnum, GlInt)| Command::TexGen(axis, name, one(Shape::of_gen(name), value)))),
    api!(Opengl32, "glTexGeniv", narrow pure(view) command::tex_gen::<i32>),
    api!(Opengl32, "glTexParameterf", Do(|(GlEnum(target), GlEnum(name), value): (GlEnum, GlEnum, f32)| Command::TexParameter(target, name, one(Shape::of_texture(name), value)))),
    api!(Opengl32, "glTexParameterfv", narrow pure(view) command::tex_parameter::<f32>),
    api!(Opengl32, "glTexParameteri", Do(|(GlEnum(target), GlEnum(name), GlInt(value)): (GlEnum, GlEnum, GlInt)| Command::TexParameter(target, name, one(Shape::of_texture(name), value)))),
    api!(Opengl32, "glTexParameteriv", narrow pure(view) command::tex_parameter::<i32>),
];

/// 一つの数 `value` で渡した、並びが `shape` の値。
///
/// # 契約
/// - 後: 色の成分は倍率を掛ける @test(sake::guests gltexenv::the_default_host_matches_windows)
fn one<T: Component>(shape: Shape, value: T) -> Given {
    Given::One(shape.number(value))
}

/// 初めの成分が `given` の、今のテクスチャの座標にする呼び出し。
///
/// # 契約
/// - 後: 渡さない成分は 0、最後の成分だけは 1 @test(sake::guests gltexenv::the_default_host_matches_windows)
fn coords<T: Component>(given: &[T]) -> Command {
    let mut coords = [0.0, 0.0, 0.0, 1.0];
    for (to, from) in coords.iter_mut().zip(given) {
        *to = from.number();
    }
    Command::TexCoord(coords)
}
