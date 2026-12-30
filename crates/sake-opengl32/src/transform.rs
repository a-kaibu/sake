//! 行列・窓・切り取る面・状態の積み場と、図形の始めの関数。

use sake_gl::command::{Command, calls};
use sake_gl::component::Component;
use sake_gl::matrix::{Matrix, Planes};

use sake::win::api::{Api, api};
use sake::win::args::{GlBits, GlEnum};

use super::commands::{Behind, Do};
use super::view::view;

/// 行列と窓の関数。
pub static APIS: [Api; 24] = [
    api!(Opengl32, "glBegin", Do(|(mode,): (GlEnum,)| Command::Begin(mode.0))),
    api!(Opengl32, "glClipPlane", narrow pure(view) calls::clip_plane),
    api!(Opengl32, "glDepthRange", Do(Command::DepthRange)),
    api!(Opengl32, "glFinish", Do(|(): ()| Command::Flush)),
    api!(Opengl32, "glFlush", Do(|(): ()| Command::Flush)),
    api!(Opengl32, "glFrustum", Do(|planes: [f64; 6]| Command::Frustum(sides(planes)))),
    api!(Opengl32, "glLoadIdentity", Do(|(): ()| Command::LoadIdentity)),
    api!(Opengl32, "glLoadMatrixd", Behind(|parts: [f64; 16]| Command::LoadMatrix(matrix(parts)))),
    api!(Opengl32, "glLoadMatrixf", Behind(|parts: [f32; 16]| Command::LoadMatrix(matrix(parts)))),
    api!(Opengl32, "glMatrixMode", Do(|(mode,): (GlEnum,)| Command::MatrixMode(mode.0))),
    api!(Opengl32, "glMultMatrixd", Behind(|parts: [f64; 16]| Command::MultMatrix(matrix(parts)))),
    api!(Opengl32, "glMultMatrixf", Behind(|parts: [f32; 16]| Command::MultMatrix(matrix(parts)))),
    api!(Opengl32, "glOrtho", Do(|planes: [f64; 6]| Command::Ortho(sides(planes)))),
    api!(Opengl32, "glPopAttrib", Do(|(): ()| Command::PopAttrib)),
    api!(Opengl32, "glPopMatrix", Do(|(): ()| Command::PopMatrix)),
    api!(Opengl32, "glPushAttrib", Do(|(mask,): (GlBits,)| Command::PushAttrib(mask.0))),
    api!(Opengl32, "glPushMatrix", Do(|(): ()| Command::PushMatrix)),
    api!(Opengl32, "glRotated", Do(rotation::<f64>)),
    api!(Opengl32, "glRotatef", Do(rotation::<f32>)),
    api!(Opengl32, "glScaled", Do(scale::<f64>)),
    api!(Opengl32, "glScalef", Do(scale::<f32>)),
    api!(Opengl32, "glTranslated", Do(translation::<f64>)),
    api!(Opengl32, "glTranslatef", Do(translation::<f32>)),
    api!(Opengl32, "glViewport", Do(Command::Viewport)),
];

/// 列の順の十六の数の行列。
///
/// # 契約
/// - 後: 四つずつが列の行列 (倍精度は丸める) @test(sake::guests glset::the_default_host_matches_windows)
pub(super) fn matrix<T: Component>(parts: [T; 16]) -> Matrix {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = parts.map(Component::number);
    Matrix([[a, b, c, d], [e, f, g, h], [i, j, k, l], [m, n, o, p]])
}

/// glOrtho と glFrustum の引数。
///
/// # 契約
/// - 後: 引数の順の左、右、下、上、手前、奥 @test(sake::guests glset::the_default_host_matches_windows)
pub(super) const fn sides([left, right, bottom, top, near, far]: [f64; 6]) -> Planes {
    Planes { left, right, bottom, top, near, far }
}

/// 回す呼び出し。
///
/// # 契約
/// - 後: 度と軸の回転を掛ける @test(sake::guests glset::the_default_host_matches_windows)
fn rotation<T: Component>(turn: [T; 4]) -> Command {
    let [degrees, x, y, z] = turn.map(Component::number);
    Command::MultMatrix(Matrix::rotation(degrees, x, y, z))
}

/// 伸ばす呼び出し。
///
/// # 契約
/// - 後: 軸ごとの倍率を掛ける @test(sake::guests glset::the_default_host_matches_windows)
fn scale<T: Component>(factors: [T; 3]) -> Command {
    Command::Scale(factors.map(Component::number))
}

/// 動かす呼び出し。
///
/// # 契約
/// - 後: 平行移動を掛ける @test(sake::guests glset::the_default_host_matches_windows)
fn translation<T: Component>(shift: [T; 3]) -> Command {
    let [x, y, z] = shift.map(Component::number);
    Command::MultMatrix(Matrix::translation(x, y, z))
}