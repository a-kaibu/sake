//! 光・材質・霧の関数。並びで渡す形は、読む数の個数が名前で決まる ([`Shape`])。

use sake_gl::command::layout::Shape;
use sake_gl::command::{Command, Given};
use sake_gl::component::Component;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::Layout;
use sake::win::api::{Api, api};
use sake::win::args::{GlEnum, GlInt};
use sake::win::ctx::Ctx;

use super::Opengl32;
use super::orders::submit;
use super::commands::{Do, current};

/// 光と材質と霧の関数。
pub static APIS: [Api; 17] = [
    api!(Opengl32, "glColorMaterial", Do(|(GlEnum(face), GlEnum(color)): (GlEnum, GlEnum)| Command::ColorMaterial(face, color))),
    api!(Opengl32, "glFogf", Do(|(GlEnum(name), value): (GlEnum, f32)| Command::Fog(name, Given::One(value)))),
    api!(Opengl32, "glFogfv", fog::<f32>),
    api!(Opengl32, "glFogi", Do(|(GlEnum(name), GlInt(value)): (GlEnum, GlInt)| Command::Fog(name, Given::One(value.number())))),
    api!(Opengl32, "glFogiv", fog::<i32>),
    api!(Opengl32, "glLightModelf", Do(|(GlEnum(name), value): (GlEnum, f32)| Command::LightModel(name, Given::One(value)))),
    api!(Opengl32, "glLightModelfv", scene::<f32>),
    api!(Opengl32, "glLightModeli", Do(|(GlEnum(name), GlInt(value)): (GlEnum, GlInt)| Command::LightModel(name, Given::One(value.number())))),
    api!(Opengl32, "glLightModeliv", scene::<i32>),
    api!(Opengl32, "glLightf", Do(|(GlEnum(light), GlEnum(name), value): (GlEnum, GlEnum, f32)| Command::Light(light, name, Given::One(value)))),
    api!(Opengl32, "glLightfv", light::<f32>),
    api!(Opengl32, "glLighti", Do(|(GlEnum(light), GlEnum(name), GlInt(value)): (GlEnum, GlEnum, GlInt)| Command::Light(light, name, Given::One(value.number())))),
    api!(Opengl32, "glLightiv", light::<i32>),
    api!(Opengl32, "glMaterialf", Do(|(GlEnum(face), GlEnum(name), value): (GlEnum, GlEnum, f32)| Command::Material(face, name, Given::One(value)))),
    api!(Opengl32, "glMaterialfv", material::<f32>),
    api!(Opengl32, "glMateriali", Do(|(GlEnum(face), GlEnum(name), GlInt(value)): (GlEnum, GlEnum, GlInt)| Command::Material(face, name, Given::One(value.number())))),
    api!(Opengl32, "glMaterialiv", material::<i32>),
];

/// 番地 `at` の、形 `shape` の型 `T` の数を読み、`command` の作る呼び出しを行う。
///
/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: 形の個数だけを読む。整数の色は倍率を掛ける。文脈が無ければ何も読まない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
#[flux_rs::spec(fn<T, F>(&mut Ctx<Opengl32>, Shape, Va, F) -> Result<Reply, End>)]
pub(super) fn vector<T: Component, F: FnOnce(Given) -> Command>(ctx: &mut Ctx<'_, '_, Opengl32>, shape: Shape, at: Va, command: F) -> Result<Reply, End>
where
    [T; 1]: Layout,
    [T; 3]: Layout,
    [T; 4]: Layout,
{
    if !current(ctx) {
        return Ok(Reply::Return(0));
    }
    let value = |value: T| shape.number(value);
    let values = match shape {
        Shape::Unknown => Ok([0.0; 4]),
        Shape::One | Shape::Part => ctx.read_or_raise::<[T; 1]>(at)?.map(|[x]| [value(x), 0.0, 0.0, 0.0]),
        Shape::Three => ctx.read_or_raise::<[T; 3]>(at)?.map(|[x, y, z]| [value(x), value(y), value(z), 0.0]),
        Shape::Four | Shape::Color => ctx.read_or_raise::<[T; 4]>(at)?.map(|values| values.map(value)),
    };
    match values {
        Ok(values) => submit(ctx, command(Given::Many(values)).into()),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: 名前の要る数だけを読み、glFog の値を変える。文脈が無ければ何も読まない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
#[flux_rs::spec(fn<T>(&mut Ctx<Opengl32>, (GlEnum, Va)) -> Result<Reply, End>)]
fn fog<T: Component>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(name), at): (GlEnum, Va)) -> Result<Reply, End>
where
    [T; 1]: Layout,
    [T; 3]: Layout,
    [T; 4]: Layout,
{
    vector::<T, _>(ctx, Shape::of_fog(name), at, |given| Command::Fog(name, given))
}

/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: 名前の要る数だけを読み、glLightModel の値を変える。文脈が無ければ何も読まない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
#[flux_rs::spec(fn<T>(&mut Ctx<Opengl32>, (GlEnum, Va)) -> Result<Reply, End>)]
fn scene<T: Component>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(name), at): (GlEnum, Va)) -> Result<Reply, End>
where
    [T; 1]: Layout,
    [T; 3]: Layout,
    [T; 4]: Layout,
{
    vector::<T, _>(ctx, Shape::of_scene(name), at, |given| Command::LightModel(name, given))
}

/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: 名前の要る数だけを読み、glLight の値を変える。文脈が無ければ何も読まない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
#[flux_rs::spec(fn<T>(&mut Ctx<Opengl32>, (GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn light<T: Component>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(light), GlEnum(name), at): (GlEnum, GlEnum, Va)) -> Result<Reply, End>
where
    [T; 1]: Layout,
    [T; 3]: Layout,
    [T; 4]: Layout,
{
    vector::<T, _>(ctx, Shape::of_light(name), at, |given| Command::Light(light, name, given))
}

/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: 名前の要る数だけを読み、glMaterial の値を変える。文脈が無ければ何も読まない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
#[flux_rs::spec(fn<T>(&mut Ctx<Opengl32>, (GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn material<T: Component>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(face), GlEnum(name), at): (GlEnum, GlEnum, Va)) -> Result<Reply, End>
where
    [T; 1]: Layout,
    [T; 3]: Layout,
    [T; 4]: Layout,
{
    vector::<T, _>(ctx, Shape::of_material(name), at, |given| Command::Material(face, name, given))
}
