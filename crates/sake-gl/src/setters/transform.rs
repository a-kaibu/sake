//! 行列・窓・状態の積み場を置く関数と、図形の始め。

use sake_mem::guest::Va;
use sake_winapi::args::{GlBits, GlEnum, GlInt, SingleBits};
use sake_winapi::portable::DoubleBits;
use sake_winapi::step::{Answer, Halt};

use super::{double, set, single};
use crate::command::Command;
use crate::component::{Component, Stored};
use crate::matrix::{Matrix, Planes};
use crate::memory::Places;
use crate::number::index;
use crate::select::NameOp;
use crate::view::View;

/// 番地 `at` の列の順の十六の数の行列を読み、`command` の作る呼び出しを行う。文脈が無ければ何も読まない。
fn matrix<T: Stored>(mut state: View<'_>, at: Va, command: impl FnOnce(Matrix) -> Command) -> Result<Answer, Halt> {
    if state.current.is_none() {
        return Ok(Answer::new(0));
    }
    let bytes = state.guest.read_vec(at, index(Places { start: at.get(), stride: T::SIZE }.length(16)))?;
    let mut parts = [0.0; 16];
    for (to, from) in parts.iter_mut().zip(T::list(&bytes)) {
        *to = Component::number(from);
    }
    set(state, command(Matrix::columns::<f32>(parts)))
}

/// `glOrtho` と `glFrustum` の、左、右、下、上、手前、奥。
fn planes(parts: (DoubleBits, DoubleBits, DoubleBits, DoubleBits, DoubleBits, DoubleBits)) -> Planes {
    let (left, right, bottom, top, near, far) = parts;
    let [left, right, bottom, top, near, far] = [left, right, bottom, top, near, far].map(double);
    Planes { left, right, bottom, top, near, far }
}

/// 度 `degrees` と軸の回転を掛ける呼び出し。
fn rotation<T: Component>([degrees, x, y, z]: [T; 4]) -> Command {
    Command::Rotate([degrees, x, y, z].map(Component::number))
}

/// 平行移動を掛ける呼び出し。
fn translation<T: Component>(shift: [T; 3]) -> Command {
    Command::Translate(shift.map(Component::number))
}

/// `glBegin(mode)`。
///
/// # Errors
///
/// 無い。
pub fn begin(state: View<'_>, (GlEnum(mode),): (GlEnum,)) -> Result<Answer, Halt> {
    set(state, Command::Begin(mode))
}

/// `glDepthRange(near, far)`。
///
/// # Errors
///
/// 無い。
pub fn depth_range(state: View<'_>, (near, far): (DoubleBits, DoubleBits)) -> Result<Answer, Halt> {
    set(state, Command::DepthRange([near, far].map(double)))
}

/// `glInitNames()`。
///
/// # Errors
///
/// 無い。
pub fn init_names(state: View<'_>, (): ()) -> Result<Answer, Halt> {
    set(state, Command::Name(NameOp::Init))
}

/// `glLoadName(name)`。
///
/// # Errors
///
/// 無い。
pub fn load_name(state: View<'_>, (GlEnum(name),): (GlEnum,)) -> Result<Answer, Halt> {
    set(state, Command::Name(NameOp::Load(name)))
}

/// `glPushName(name)`。
///
/// # Errors
///
/// 無い。
pub fn push_name(state: View<'_>, (GlEnum(name),): (GlEnum,)) -> Result<Answer, Halt> {
    set(state, Command::Name(NameOp::Push(name)))
}

/// `glPopName()`。
///
/// # Errors
///
/// 無い。
pub fn pop_name(state: View<'_>, (): ()) -> Result<Answer, Halt> {
    set(state, Command::Name(NameOp::Pop))
}

/// `glPassThrough(token)`。
///
/// # Errors
///
/// 無い。
pub fn pass_through(state: View<'_>, (value,): (SingleBits,)) -> Result<Answer, Halt> {
    set(state, Command::PassThrough(single(value)))
}

/// `glFlush()` と `glFinish()`。
///
/// # Errors
///
/// 無い。
pub fn flush(state: View<'_>, (): ()) -> Result<Answer, Halt> {
    set(state, Command::Flush)
}

/// `glFrustum(left, right, bottom, top, zNear, zFar)`。
///
/// # Errors
///
/// 無い。
pub fn frustum(state: View<'_>, parts: (DoubleBits, DoubleBits, DoubleBits, DoubleBits, DoubleBits, DoubleBits)) -> Result<Answer, Halt> {
    set(state, Command::Frustum(planes(parts)))
}

/// `glOrtho(left, right, bottom, top, zNear, zFar)`。
///
/// # Errors
///
/// 無い。
pub fn ortho(state: View<'_>, parts: (DoubleBits, DoubleBits, DoubleBits, DoubleBits, DoubleBits, DoubleBits)) -> Result<Answer, Halt> {
    set(state, Command::Ortho(planes(parts)))
}

/// `glLoadIdentity()`。
///
/// # Errors
///
/// 無い。
pub fn load_identity(state: View<'_>, (): ()) -> Result<Answer, Halt> {
    set(state, Command::LoadIdentity)
}

/// `glLoadMatrix{f,d}(m)`。
///
/// # Errors
///
/// 読めない番地がある。
pub fn load_matrix<T: Stored>(state: View<'_>, (at,): (Va,)) -> Result<Answer, Halt> {
    matrix::<T>(state, at, Command::LoadMatrix)
}

/// `glMultMatrix{f,d}(m)`。
///
/// # Errors
///
/// 読めない番地がある。
pub fn mult_matrix<T: Stored>(state: View<'_>, (at,): (Va,)) -> Result<Answer, Halt> {
    matrix::<T>(state, at, Command::MultMatrix)
}

/// `glMatrixMode(mode)`。
///
/// # Errors
///
/// 無い。
pub fn matrix_mode(state: View<'_>, (GlEnum(mode),): (GlEnum,)) -> Result<Answer, Halt> {
    set(state, Command::MatrixMode(mode))
}

/// `glPopAttrib()`。
///
/// # Errors
///
/// 無い。
pub fn pop_attrib(state: View<'_>, (): ()) -> Result<Answer, Halt> {
    set(state, Command::PopAttrib)
}

/// `glPushAttrib(mask)`。
///
/// # Errors
///
/// 無い。
pub fn push_attrib(state: View<'_>, (GlBits(mask),): (GlBits,)) -> Result<Answer, Halt> {
    set(state, Command::PushAttrib(mask))
}

/// `glPopMatrix()`。
///
/// # Errors
///
/// 無い。
pub fn pop_matrix(state: View<'_>, (): ()) -> Result<Answer, Halt> {
    set(state, Command::PopMatrix)
}

/// `glPushMatrix()`。
///
/// # Errors
///
/// 無い。
pub fn push_matrix(state: View<'_>, (): ()) -> Result<Answer, Halt> {
    set(state, Command::PushMatrix)
}

/// `glRotated(angle, x, y, z)`。
///
/// # Errors
///
/// 無い。
pub fn rotate_double(state: View<'_>, (degrees, x, y, z): (DoubleBits, DoubleBits, DoubleBits, DoubleBits)) -> Result<Answer, Halt> {
    set(state, rotation([degrees, x, y, z].map(double)))
}

/// `glRotatef(angle, x, y, z)`。
///
/// # Errors
///
/// 無い。
pub fn rotate_single(state: View<'_>, (degrees, x, y, z): (SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    set(state, rotation([degrees, x, y, z].map(single)))
}

/// `glScaled(x, y, z)`。
///
/// # Errors
///
/// 無い。
pub fn scale_double(state: View<'_>, (x, y, z): (DoubleBits, DoubleBits, DoubleBits)) -> Result<Answer, Halt> {
    set(state, Command::Scale([x, y, z].map(double).map(Component::number)))
}

/// `glScalef(x, y, z)`。
///
/// # Errors
///
/// 無い。
pub fn scale_single(state: View<'_>, (x, y, z): (SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    set(state, Command::Scale([x, y, z].map(single)))
}

/// `glTranslated(x, y, z)`。
///
/// # Errors
///
/// 無い。
pub fn translate_double(state: View<'_>, (x, y, z): (DoubleBits, DoubleBits, DoubleBits)) -> Result<Answer, Halt> {
    set(state, translation([x, y, z].map(double)))
}

/// `glTranslatef(x, y, z)`。
///
/// # Errors
///
/// 無い。
pub fn translate_single(state: View<'_>, (x, y, z): (SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    set(state, translation([x, y, z].map(single)))
}

/// `glViewport(x, y, width, height)`。
///
/// # Errors
///
/// 無い。
pub fn viewport(state: View<'_>, (x, y, width, height): (GlInt, GlInt, GlInt, GlInt)) -> Result<Answer, Halt> {
    set(state, Command::Viewport([x, y, width, height].map(|GlInt(value)| value)))
}
