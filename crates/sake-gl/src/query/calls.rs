//! 文脈の状態を読む関数のうち、描く先の面の要らないもの (glGetError・glIsEnabled と、光・材質・テクスチャの値)。
//! 誤りと、文脈の無いときは何も書かない。

use sake_mem::guest::Va;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{GlEnum, GlInt};
use sake_winapi::step::{Answer, Halt};

use super::Ask;
use crate::error::GlError;
use crate::value::Value;
use crate::view::View;

mod attribute;
pub use attribute::{get_vertex_attrib, get_vertex_attrib_pointer};
#[cfg(test)]
mod tests;

/// 状態の値を書く型 (glGetBooleanv から glGetDoublev の、読む側の型)。
pub trait Written {
    /// 一つの値のバイト。
    type Bytes: IntoIterator<Item = u8>;

    /// 一つの値のバイト数。
    const SIZE: u32;

    /// 値 `value` のバイト。
    ///
    /// # 契約
    /// - 後: この型にした値 @test(sake-gl query::calls::tests::values_are_written_in_the_asked_type)
    fn written(value: Value) -> Self::Bytes;
}

impl Written for u8 {
    type Bytes = [u8; 1];

    const SIZE: u32 = 1;

    fn written(value: Value) -> [u8; 1] {
        [u8::from(value.boolean())]
    }
}

impl Written for i32 {
    type Bytes = [u8; 4];

    const SIZE: u32 = 4;

    fn written(value: Value) -> [u8; 4] {
        value.integer().to_le_bytes()
    }
}

impl Written for f32 {
    type Bytes = [u8; 4];

    const SIZE: u32 = 4;

    fn written(value: Value) -> [u8; 4] {
        value.float().to_le_bytes()
    }
}

impl Written for f64 {
    type Bytes = [u8; 8];

    const SIZE: u32 = 8;

    fn written(value: Value) -> [u8; 8] {
        value.double().to_le_bytes()
    }
}

impl View<'_> {
    /// `values` のそれぞれを型 `T` にして番地 `at` から並べて書く。値が無ければ何も書かない。
    pub(crate) fn store<T: Written>(&mut self, at: Va, values: Option<Vec<Value>>) -> Result<Answer, Halt> {
        if let Some(values) = values {
            let bytes: Vec<u8> = values.into_iter().flat_map(T::written).collect();
            self.put_whole(at, &bytes, T::SIZE)?;
        }
        Ok(Answer::new(0))
    }
}

/// `glGetError()`。
///
/// # 契約
/// - 後: 最初の誤りの語で、誤りは消える。文脈が無いか glBegin と glEnd の間は GL_INVALID_OPERATION @test(sake-gl query::calls::tests::errors_and_capabilities)
pub fn get_error(state: View<'_>, (): ()) -> Result<Answer, Halt> {
    let error = match state.current {
        Some((context, _)) => {
            context.restore_color();
            context.ask_error()
        }
        None => Some(GlError::InvalidOperation),
    };
    Ok(Answer::new(error.map(GlError::code).absent(Absent::Unset, 0)))
}

/// `glIsEnabled(cap)`。
///
/// # 契約
/// - 後: 機能が入っていれば 1。誤りと、文脈の無いときは 0 @test(sake-gl query::calls::tests::errors_and_capabilities)
pub fn is_enabled(mut state: View<'_>, (GlEnum(cap),): (GlEnum,)) -> Result<Answer, Halt> {
    let on = state.ask(|context, _| context.enabled(cap)).absent(Absent::Unset, false);
    Ok(Answer::new(u32::from(on)))
}

/// `glGetLight*(light, name, params)`。
///
/// # 契約
/// - 後: 光の値を型 `T` で書く @test(sake-gl query::calls::tests::values_are_written_in_the_asked_type)
pub fn get_light<T: Written>(mut state: View<'_>, (GlEnum(light), GlEnum(name), at): (GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    let values = state.ask(|context, _| context.light(Ask { of: light, name }));
    state.store::<T>(at, values)
}

/// `glGetMaterial*(face, name, params)`。
///
/// # 契約
/// - 後: 材質の値を型 `T` で書く @test(sake-gl query::calls::tests::values_are_written_in_the_asked_type)
pub fn get_material<T: Written>(mut state: View<'_>, (GlEnum(face), GlEnum(name), at): (GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    let values = state.ask(|context, _| context.material(Ask { of: face, name }));
    state.store::<T>(at, values)
}

/// `glGetClipPlane(plane, equation)`。
///
/// # 契約
/// - 後: 目の座標の式を倍精度で書く @test(sake-gl query::calls::tests::values_are_written_in_the_asked_type)
pub fn get_clip_plane(mut state: View<'_>, (GlEnum(plane), at): (GlEnum, Va)) -> Result<Answer, Halt> {
    let values = state.ask(|context, _| context.plane(plane));
    state.store::<f64>(at, values)
}

/// `glGetTexEnv*(target, name, params)`。
///
/// # 契約
/// - 後: テクスチャの合わせ方の値を型 `T` で書く @test(sake-gl query::calls::tests::values_are_written_in_the_asked_type)
pub fn get_tex_env<T: Written>(mut state: View<'_>, (GlEnum(target), GlEnum(name), at): (GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    let values = state.act(|context, _| context.env_value(Ask { of: target, name }));
    state.store::<T>(at, values)
}

/// `glGetTexGen*(coord, name, params)`。
///
/// # 契約
/// - 後: 座標の作り方の値を型 `T` で書く @test(sake-gl query::calls::tests::values_are_written_in_the_asked_type)
pub fn get_tex_gen<T: Written>(mut state: View<'_>, (GlEnum(axis), GlEnum(name), at): (GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    let values = state.act(|context, _| context.gen_value(Ask { of: axis, name }));
    state.store::<T>(at, values)
}

/// `glGetTexParameter*(target, name, params)`。
///
/// # 契約
/// - 後: 今のテクスチャの値を型 `T` で書く @test(sake-gl query::calls::tests::values_are_written_in_the_asked_type)
pub fn get_tex_parameter<T: Written>(mut state: View<'_>, (GlEnum(target), GlEnum(name), at): (GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    let values = state.ask(|context, shared| context.texture_value(shared, Ask { of: target, name }));
    state.store::<T>(at, values)
}

/// `glGetTexLevelParameter*(target, level, name, params)`。
///
/// # 契約
/// - 後: 段の値を型 `T` で書く @test(sake-gl query::calls::tests::values_are_written_in_the_asked_type)
pub fn get_tex_level<T: Written>(mut state: View<'_>, (GlEnum(target), GlInt(level), GlEnum(name), at): (GlEnum, GlInt, GlEnum, Va)) -> Result<Answer, Halt> {
    let values = state.ask(|context, shared| context.level_value(shared, Ask { of: target, name }, level));
    state.store::<T>(at, values)
}
