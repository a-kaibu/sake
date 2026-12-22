//! 行列・窓・切り取る面・状態の積み場と、図形の始めと終わりの関数。

use sake_gl::command::Command;
use sake_gl::component::Component;
use sake_gl::matrix::{Matrix, Planes};
use sake_gl::number::narrow;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;

use super::Opengl32;
use super::commands::{Behind, Do, current, run};

/// 行列と窓の関数。
pub static APIS: [Api; 25] = [
    api!(Opengl32, "glBegin", Do(|(mode,): (u32,)| Command::Begin(mode))),
    api!(Opengl32, "glClipPlane", clip_plane),
    api!(Opengl32, "glDepthRange", Do(Command::DepthRange)),
    api!(Opengl32, "glEnd", Do(|(): ()| Command::End)),
    api!(Opengl32, "glFinish", Do(|(): ()| Command::Flush)),
    api!(Opengl32, "glFlush", Do(|(): ()| Command::Flush)),
    api!(Opengl32, "glFrustum", Do(|planes: [f64; 6]| Command::Frustum(sides(planes)))),
    api!(Opengl32, "glLoadIdentity", Do(|(): ()| Command::LoadMatrix(Matrix::IDENTITY))),
    api!(Opengl32, "glLoadMatrixd", Behind(|parts: [f64; 16]| Command::LoadMatrix(matrix(parts)))),
    api!(Opengl32, "glLoadMatrixf", Behind(|parts: [f32; 16]| Command::LoadMatrix(matrix(parts)))),
    api!(Opengl32, "glMatrixMode", Do(|(mode,): (u32,)| Command::MatrixMode(mode))),
    api!(Opengl32, "glMultMatrixd", Behind(|parts: [f64; 16]| Command::MultMatrix(matrix(parts)))),
    api!(Opengl32, "glMultMatrixf", Behind(|parts: [f32; 16]| Command::MultMatrix(matrix(parts)))),
    api!(Opengl32, "glOrtho", Do(|planes: [f64; 6]| Command::Ortho(sides(planes)))),
    api!(Opengl32, "glPopAttrib", Do(|(): ()| Command::PopAttrib)),
    api!(Opengl32, "glPopMatrix", Do(|(): ()| Command::PopMatrix)),
    api!(Opengl32, "glPushAttrib", Do(|(mask,): (u32,)| Command::PushAttrib(mask))),
    api!(Opengl32, "glPushMatrix", Do(|(): ()| Command::PushMatrix)),
    api!(Opengl32, "glRotated", Do(|turn: [f64; 4]| rotation(turn.map(narrow)))),
    api!(Opengl32, "glRotatef", Do(|(degrees, x, y, z): (f32, f32, f32, f32)| rotation([degrees, x, y, z]))),
    api!(Opengl32, "glScaled", Do(|scale: [f64; 3]| Command::Scale(scale.map(narrow)))),
    api!(Opengl32, "glScalef", Do(|(x, y, z): (f32, f32, f32)| Command::Scale([x, y, z]))),
    api!(Opengl32, "glTranslated", Do(|shift: [f64; 3]| translation(shift.map(narrow)))),
    api!(Opengl32, "glTranslatef", Do(|(x, y, z): (f32, f32, f32)| translation([x, y, z]))),
    api!(Opengl32, "glViewport", Do(|(x, y, width, height): (i32, i32, i32, i32)| Command::Viewport([x, y, width, height]))),
];

/// 列の順の十六の数の行列。
///
/// # 契約
/// - 後: 四つずつが列の行列 (倍精度は丸める) @test(sake::guests glset::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
#[flux_rs::spec(fn<T>([T; 16]) -> Matrix)]
fn matrix<T: Component>(parts: [T; 16]) -> Matrix {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = parts.map(Component::number);
    Matrix([[a, b, c, d], [e, f, g, h], [i, j, k, l], [m, n, o, p]])
}

/// glOrtho と glFrustum の引数。
///
/// # 契約
/// - 後: 引数の順の左、右、下、上、手前、奥 @test(sake::guests glset::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
#[flux_rs::spec(fn([f64; 6]) -> Planes)]
const fn sides([left, right, bottom, top, near, far]: [f64; 6]) -> Planes {
    Planes { left, right, bottom, top, near, far }
}

/// 回す呼び出し。
///
/// # 契約
/// - 後: 度と軸の回転を掛ける @test(sake::guests glset::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
#[flux_rs::spec(fn([f32; 4]) -> Command)]
fn rotation([degrees, x, y, z]: [f32; 4]) -> Command {
    Command::MultMatrix(Matrix::rotation(degrees, x, y, z))
}

/// 動かす呼び出し。
///
/// # 契約
/// - 後: 平行移動を掛ける @test(sake::guests glset::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
#[flux_rs::spec(fn([f32; 3]) -> Command)]
const fn translation([x, y, z]: [f32; 3]) -> Command {
    Command::MultMatrix(Matrix::translation(x, y, z))
}

/// # 契約
/// - 拒む: 読めない式は access violation
/// - 後: 今の文脈の切り取る面を、番地の四つの数の式にする。文脈が無ければ何も読まない @test(sake::guests glset::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (u32, Va)) -> Result<Reply, End>)]
fn clip_plane(ctx: &mut Ctx<'_, '_, Opengl32>, (plane, at): (u32, Va)) -> Result<Reply, End> {
    if !current(ctx) {
        return Ok(Reply::Return(0));
    }
    Ok(match ctx.read_or_raise::<[f64; 4]>(at)? {
        Ok(equation) => run(ctx, &Command::ClipPlane(plane, equation)),
        Err(reply) => reply,
    })
}
