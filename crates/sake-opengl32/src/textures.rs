//! テクスチャの値の関数 (glTexParameter・glTexEnv・glTexGen・glTexCoord と、それぞれを読む関数)。

use sake_gl::query::Ask;
use sake_gl::command::layout::Shape;
use sake_gl::command::{Command, Given};
use sake_gl::component::Component;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::Layout;
use sake::win::api::{Api, api};
use sake::win::args::{GlEnum, GlInt};
use sake::win::ctx::{Ctx, Then};

use super::Opengl32;
use super::commands::{Backward, Behind, Do};
use super::lighting::vector;
use super::query::{Written, ask, ask_both, store};

/// テクスチャの値の関数。
pub static APIS: [Api; 55] = [
    api!(Opengl32, "glGetTexEnvfv", get_env::<f32>),
    api!(Opengl32, "glGetTexEnviv", get_env::<i32>),
    api!(Opengl32, "glGetTexGendv", get_gen::<f64>),
    api!(Opengl32, "glGetTexGenfv", get_gen::<f32>),
    api!(Opengl32, "glGetTexGeniv", get_gen::<i32>),
    api!(Opengl32, "glGetTexLevelParameterfv", get_level::<f32>),
    api!(Opengl32, "glGetTexLevelParameteriv", get_level::<i32>),
    api!(Opengl32, "glGetTexParameterfv", get_param::<f32>),
    api!(Opengl32, "glGetTexParameteriv", get_param::<i32>),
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
    api!(Opengl32, "glTexEnvfv", env::<f32>),
    api!(Opengl32, "glTexEnvi", Do(|(GlEnum(target), GlEnum(name), GlInt(value)): (GlEnum, GlEnum, GlInt)| Command::TexEnv(target, name, one(Shape::of_env(name), value)))),
    api!(Opengl32, "glTexEnviv", env::<i32>),
    api!(Opengl32, "glTexGend", Do(|Then((GlEnum(axis), GlEnum(name)), [value]): Then<(GlEnum, GlEnum), [f64; 1]>| Command::TexGen(axis, name, one(Shape::of_gen(name), value)))),
    api!(Opengl32, "glTexGendv", axis::<f64>),
    api!(Opengl32, "glTexGenf", Do(|(GlEnum(axis), GlEnum(name), value): (GlEnum, GlEnum, f32)| Command::TexGen(axis, name, one(Shape::of_gen(name), value)))),
    api!(Opengl32, "glTexGenfv", axis::<f32>),
    api!(Opengl32, "glTexGeni", Do(|(GlEnum(axis), GlEnum(name), GlInt(value)): (GlEnum, GlEnum, GlInt)| Command::TexGen(axis, name, one(Shape::of_gen(name), value)))),
    api!(Opengl32, "glTexGeniv", axis::<i32>),
    api!(Opengl32, "glTexParameterf", Do(|(GlEnum(target), GlEnum(name), value): (GlEnum, GlEnum, f32)| Command::TexParameter(target, name, one(Shape::of_texture(name), value)))),
    api!(Opengl32, "glTexParameterfv", param::<f32>),
    api!(Opengl32, "glTexParameteri", Do(|(GlEnum(target), GlEnum(name), GlInt(value)): (GlEnum, GlEnum, GlInt)| Command::TexParameter(target, name, one(Shape::of_texture(name), value)))),
    api!(Opengl32, "glTexParameteriv", param::<i32>),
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

/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: 名前の要る数だけを読み、glTexEnv の値を変える。文脈が無ければ何も読まない @test(sake::guests gltexenv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
#[flux_rs::spec(fn<T>(&mut Ctx<Opengl32>, (GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn env<T: Component>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(target), GlEnum(name), at): (GlEnum, GlEnum, Va)) -> Result<Reply, End>
where
    [T; 1]: Layout,
    [T; 3]: Layout,
    [T; 4]: Layout,
{
    vector::<T, _>(ctx, Shape::of_env(name), at, |given| Command::TexEnv(target, name, given))
}

/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: 名前の要る数だけを読み、glTexGen の値を変える。文脈が無ければ何も読まない @test(sake::guests gltexenv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
#[flux_rs::spec(fn<T>(&mut Ctx<Opengl32>, (GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn axis<T: Component>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(axis), GlEnum(name), at): (GlEnum, GlEnum, Va)) -> Result<Reply, End>
where
    [T; 1]: Layout,
    [T; 3]: Layout,
    [T; 4]: Layout,
{
    vector::<T, _>(ctx, Shape::of_gen(name), at, |given| Command::TexGen(axis, name, given))
}

/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: 名前の要る数だけを読み、glTexParameter の値を変える。文脈が無ければ何も読まない @test(sake::guests gltexname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
#[flux_rs::spec(fn<T>(&mut Ctx<Opengl32>, (GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn param<T: Component>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(target), GlEnum(name), at): (GlEnum, GlEnum, Va)) -> Result<Reply, End>
where
    [T; 1]: Layout,
    [T; 3]: Layout,
    [T; 4]: Layout,
{
    vector::<T, _>(ctx, Shape::of_texture(name), at, |given| Command::TexParameter(target, name, given))
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: テクスチャの合わせ方の値を型 `T` で書く。誤りと、文脈の無いときは何も書かない @test(sake::guests gltexenv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::spec(fn<T>(&mut Ctx<Opengl32>, (GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn get_env<T: Written>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(target), GlEnum(name), at): (GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    let values = ask(ctx, |context| {
        context.outside()?;
        context.groups.env.get(Ask { of: target, name })
    });
    store::<T>(ctx, at, values)
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: 座標の作り方の値を型 `T` で書く。誤りと、文脈の無いときは何も書かない @test(sake::guests gltexenv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::spec(fn<T>(&mut Ctx<Opengl32>, (GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn get_gen<T: Written>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(axis), GlEnum(name), at): (GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    let values = ask(ctx, |context| {
        context.outside()?;
        context.groups.gens.get(Ask { of: axis, name })
    });
    store::<T>(ctx, at, values)
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: 今のテクスチャの値を型 `T` で書く。誤りと、文脈の無いときは何も書かない @test(sake::guests gltexname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::spec(fn<T>(&mut Ctx<Opengl32>, (GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn get_param<T: Written>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(target), GlEnum(name), at): (GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    let values = ask_both(ctx, |context, shared| context.texture_value(shared, Ask { of: target, name }));
    store::<T>(ctx, at, values)
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: 段の値を型 `T` で書く。誤りと、文脈の無いときは何も書かない @test(sake::guests gltexlev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::spec(fn<T>(&mut Ctx<Opengl32>, (GlEnum, GlInt, GlEnum, Va)) -> Result<Reply, End>)]
fn get_level<T: Written>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(target), GlInt(level), GlEnum(name), at): (GlEnum, GlInt, GlEnum, Va)) -> Result<Reply, End> {
    let values = ask_both(ctx, |context, shared| context.level_value(shared, Ask { of: target, name }, level));
    store::<T>(ctx, at, values)
}
