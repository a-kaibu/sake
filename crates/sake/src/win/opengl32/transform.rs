//! 行列・窓・切り取る面・状態の積み場と、図形の始めの関数。

use sake_gl::command::Command;
use sake_gl::component::Component;
use sake_gl::matrix::{Matrix, Planes};

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::args::{GlBits, GlEnum};
use crate::win::ctx::Ctx;

use super::Opengl32;
use super::commands::{Behind, Do, current, run};

/// 行列と窓の関数。
pub static APIS: [Api; 24] = [
    api!(Opengl32, "glBegin", typed Do(|(mode,): (GlEnum,)| Command::Begin(mode.0))),
    api!(Opengl32, "glClipPlane", typed clip_plane),
    api!(Opengl32, "glDepthRange", typed Do(Command::DepthRange)),
    api!(Opengl32, "glFinish", typed Do(|(): ()| Command::Flush)),
    api!(Opengl32, "glFlush", typed Do(|(): ()| Command::Flush)),
    api!(Opengl32, "glFrustum", typed Do(|planes: [f64; 6]| Command::Frustum(sides(planes)))),
    api!(Opengl32, "glLoadIdentity", typed Do(|(): ()| Command::LoadIdentity)),
    api!(Opengl32, "glLoadMatrixd", typed Behind(|parts: [f64; 16]| Command::LoadMatrix(matrix(parts)))),
    api!(Opengl32, "glLoadMatrixf", typed Behind(|parts: [f32; 16]| Command::LoadMatrix(matrix(parts)))),
    api!(Opengl32, "glMatrixMode", typed Do(|(mode,): (GlEnum,)| Command::MatrixMode(mode.0))),
    api!(Opengl32, "glMultMatrixd", typed Behind(|parts: [f64; 16]| Command::MultMatrix(matrix(parts)))),
    api!(Opengl32, "glMultMatrixf", typed Behind(|parts: [f32; 16]| Command::MultMatrix(matrix(parts)))),
    api!(Opengl32, "glOrtho", typed Do(|planes: [f64; 6]| Command::Ortho(sides(planes)))),
    api!(Opengl32, "glPopAttrib", typed Do(|(): ()| Command::PopAttrib)),
    api!(Opengl32, "glPopMatrix", typed Do(|(): ()| Command::PopMatrix)),
    api!(Opengl32, "glPushAttrib", typed Do(|(mask,): (GlBits,)| Command::PushAttrib(mask.0))),
    api!(Opengl32, "glPushMatrix", typed Do(|(): ()| Command::PushMatrix)),
    api!(Opengl32, "glRotated", typed Do(rotation::<f64>)),
    api!(Opengl32, "glRotatef", typed Do(rotation::<f32>)),
    api!(Opengl32, "glScaled", typed Do(scale::<f64>)),
    api!(Opengl32, "glScalef", typed Do(scale::<f32>)),
    api!(Opengl32, "glTranslated", typed Do(translation::<f64>)),
    api!(Opengl32, "glTranslatef", typed Do(translation::<f32>)),
    api!(Opengl32, "glViewport", typed Do(Command::Viewport)),
];

/// 列の順の十六の数の行列。
///
/// # 契約
/// - 後: 四つずつが列の行列 (倍精度は丸める) @test(sake::guests glset::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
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
const fn sides([left, right, bottom, top, near, far]: [f64; 6]) -> Planes {
    Planes { left, right, bottom, top, near, far }
}

/// 回す呼び出し。
///
/// # 契約
/// - 後: 度と軸の回転を掛ける @test(sake::guests glset::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
fn rotation<T: Component>(turn: [T; 4]) -> Command {
    let [degrees, x, y, z] = turn.map(Component::number);
    Command::MultMatrix(Matrix::rotation(degrees, x, y, z))
}

/// 伸ばす呼び出し。
///
/// # 契約
/// - 後: 軸ごとの倍率を掛ける @test(sake::guests glset::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
fn scale<T: Component>(factors: [T; 3]) -> Command {
    Command::Scale(factors.map(Component::number))
}

/// 動かす呼び出し。
///
/// # 契約
/// - 後: 平行移動を掛ける @test(sake::guests glset::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
fn translation<T: Component>(shift: [T; 3]) -> Command {
    let [x, y, z] = shift.map(Component::number);
    Command::MultMatrix(Matrix::translation(x, y, z))
}

/// # 契約
/// - 拒む: 読めない式は access violation
/// - 後: 今の文脈の切り取る面を、番地の四つの数の式にする。文脈が無ければ何も読まない @test(sake::guests glset::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, Va)) -> Result<Reply, End>)]
fn clip_plane(ctx: &mut Ctx<'_, '_, Opengl32>, (plane, at): (GlEnum, Va)) -> Result<Reply, End> {
    if !current(ctx) {
        return Ok(Reply::Return(0));
    }
    Ok(match ctx.read_or_raise::<[f64; 4]>(at)? {
        Ok(equation) => run(ctx, &Command::ClipPlane(plane.0, equation)),
        Err(reply) => reply,
    })
}
