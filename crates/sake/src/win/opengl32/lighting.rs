//! 光・材質・霧の関数。並びで渡す形は、読む数の個数が名前で決まる ([`Shape`])。

use sake_gl::command::{Command, Given, Shape};
use sake_gl::component::Component;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::args::{GlEnum, GlInt};
use crate::win::ctx::Ctx;

use super::Opengl32;
use super::commands::{Do, current, run};

/// 光と材質と霧の関数。
pub static APIS: [Api; 17] = [
    api!(Opengl32, "glColorMaterial", typed Do(|(face, color): (GlEnum, GlEnum)| Command::ColorMaterial(face.0, color.0))),
    api!(Opengl32, "glFogf", typed Do(|(name, value): (GlEnum, f32)| Command::Fog(name.0, Given::One(value)))),
    api!(Opengl32, "glFogfv", typed fog_single),
    api!(Opengl32, "glFogi", typed Do(|(name, value): (GlEnum, GlInt)| Command::Fog(name.0, Given::One(value.0.cast_signed().number())))),
    api!(Opengl32, "glFogiv", typed fog_integer),
    api!(Opengl32, "glLightModelf", typed Do(|(name, value): (GlEnum, f32)| Command::LightModel(name.0, Given::One(value)))),
    api!(Opengl32, "glLightModelfv", typed scene_single),
    api!(Opengl32, "glLightModeli", typed Do(|(name, value): (GlEnum, GlInt)| Command::LightModel(name.0, Given::One(value.0.cast_signed().number())))),
    api!(Opengl32, "glLightModeliv", typed scene_integer),
    api!(Opengl32, "glLightf", typed Do(|(light, name, value): (GlEnum, GlEnum, f32)| Command::Light(light.0, name.0, Given::One(value)))),
    api!(Opengl32, "glLightfv", typed light_single),
    api!(Opengl32, "glLighti", typed Do(|(light, name, value): (GlEnum, GlEnum, GlInt)| Command::Light(light.0, name.0, Given::One(value.0.cast_signed().number())))),
    api!(Opengl32, "glLightiv", typed light_integer),
    api!(Opengl32, "glMaterialf", typed Do(|(face, name, value): (GlEnum, GlEnum, f32)| Command::Material(face.0, name.0, Given::One(value)))),
    api!(Opengl32, "glMaterialfv", typed material_single),
    api!(Opengl32, "glMateriali", typed Do(|(face, name, value): (GlEnum, GlEnum, GlInt)| Command::Material(face.0, name.0, Given::One(value.0.cast_signed().number())))),
    api!(Opengl32, "glMaterialiv", typed material_integer),
];

/// 並びの数の型。
#[derive(Clone, Copy, Debug)]
enum Number {
    /// 単精度。
    Single,
    /// 32 ビットの整数。
    Integer,
}

/// 番地 `at` の、形 `shape` の数を読み、`command` の作る呼び出しを行う。
///
/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: 形の個数だけを読む。整数の色は倍率を掛ける。文脈が無ければ何も読まない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
fn vector(ctx: &mut Ctx<'_, '_, Opengl32>, shape: Shape, number: Number, at: Va, command: impl FnOnce(Given) -> Command) -> Result<Reply, End> {
    if !current(ctx) {
        return Ok(Reply::Return(0));
    }
    let words = match shape {
        Shape::Unknown => Ok([0; 4]),
        Shape::One => ctx.read_or_raise::<[u32; 1]>(at)?.map(|[x]| [x, 0, 0, 0]),
        Shape::Three => ctx.read_or_raise::<[u32; 3]>(at)?.map(|[x, y, z]| [x, y, z, 0]),
        Shape::Four | Shape::Color => ctx.read_or_raise::<[u32; 4]>(at)?,
    };
    let words = match words {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    let given = Given::Many(words.map(|word| match number {
        Number::Single => f32::from_bits(word),
        Number::Integer if shape == Shape::Color => word.cast_signed().color(),
        Number::Integer => word.cast_signed().number(),
    }));
    Ok(run(ctx, &command(given)))
}

/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: 名前の要る数だけを読み、glFog の値を変える。文脈が無ければ何も読まない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, Va)) -> Result<Reply, End>)]
fn fog_single(ctx: &mut Ctx<'_, '_, Opengl32>, (name, at): (GlEnum, Va)) -> Result<Reply, End> {
    vector(ctx, Shape::of_fog(name.0), Number::Single, at, |given| Command::Fog(name.0, given))
}

/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: 名前の要る数だけを読み、glFog の値を変える。文脈が無ければ何も読まない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, Va)) -> Result<Reply, End>)]
fn fog_integer(ctx: &mut Ctx<'_, '_, Opengl32>, (name, at): (GlEnum, Va)) -> Result<Reply, End> {
    vector(ctx, Shape::of_fog(name.0), Number::Integer, at, |given| Command::Fog(name.0, given))
}

/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: 名前の要る数だけを読み、glLightModel の値を変える。文脈が無ければ何も読まない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, Va)) -> Result<Reply, End>)]
fn scene_single(ctx: &mut Ctx<'_, '_, Opengl32>, (name, at): (GlEnum, Va)) -> Result<Reply, End> {
    vector(ctx, Shape::of_scene(name.0), Number::Single, at, |given| Command::LightModel(name.0, given))
}

/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: 名前の要る数だけを読み、glLightModel の値を変える。文脈が無ければ何も読まない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, Va)) -> Result<Reply, End>)]
fn scene_integer(ctx: &mut Ctx<'_, '_, Opengl32>, (name, at): (GlEnum, Va)) -> Result<Reply, End> {
    vector(ctx, Shape::of_scene(name.0), Number::Integer, at, |given| Command::LightModel(name.0, given))
}

/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: 名前の要る数だけを読み、glLight の値を変える。文脈が無ければ何も読まない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn light_single(ctx: &mut Ctx<'_, '_, Opengl32>, (light, name, at): (GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    vector(ctx, Shape::of_light(name.0), Number::Single, at, |given| Command::Light(light.0, name.0, given))
}

/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: 名前の要る数だけを読み、glLight の値を変える。文脈が無ければ何も読まない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn light_integer(ctx: &mut Ctx<'_, '_, Opengl32>, (light, name, at): (GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    vector(ctx, Shape::of_light(name.0), Number::Integer, at, |given| Command::Light(light.0, name.0, given))
}

/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: 名前の要る数だけを読み、glMaterial の値を変える。文脈が無ければ何も読まない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn material_single(ctx: &mut Ctx<'_, '_, Opengl32>, (face, name, at): (GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    vector(ctx, Shape::of_material(name.0), Number::Single, at, |given| Command::Material(face.0, name.0, given))
}

/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: 名前の要る数だけを読み、glMaterial の値を変える。文脈が無ければ何も読まない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn material_integer(ctx: &mut Ctx<'_, '_, Opengl32>, (face, name, at): (GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    vector(ctx, Shape::of_material(name.0), Number::Integer, at, |given| Command::Material(face.0, name.0, given))
}
