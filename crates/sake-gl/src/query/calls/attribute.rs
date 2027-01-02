//! 汎用の頂点属性の問い合わせ (glGetVertexAttrib*)。番号を名前より先に確かめる。誤りと、文脈の無いときと、glBegin と glEnd の
//! 間は何も書かない。

use sake_mem::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::args::GlEnum;
use sake_winapi::step::{Answer, Halt};

use super::{Ask, Written};
use crate::context::Context;
use crate::error::GlError;
use crate::value::Value;
use crate::view::View;

/// GL_VERTEX_ATTRIB_ARRAY_POINTER。
const POINTER: u32 = 0x8645;

impl Context {
    /// 属性 `of` の値 `name`。番号 0 の今の値は無い (GL_INVALID_OPERATION)。
    fn vertex_attribute(&self, Ask { of, name }: Ask) -> Result<Vec<Value>, GlError> {
        let attribute = self.arrays.asked(of)?;
        let track = attribute.track;
        let word = |word: u32| Value::Int(word.cast_signed());
        let one = match name {
            0x8622 => Value::Bool(track.enabled),
            0x8623 => Value::Int(track.size),
            0x8624 => Value::Int(track.stride),
            0x8625 => word(track.kind.word()),
            0x886a => Value::Bool(attribute.normalized),
            0x889f => word(track.buffer),
            0x8626 => {
                let current = self.groups.current.generic.get(crate::number::index(of)).filter(|_| of != 0).ok_or(GlError::InvalidOperation)?;
                return Ok(current.iter().copied().map(Value::Cut).collect());
            }
            _ => return Err(GlError::InvalidEnum),
        };
        Ok(vec![one])
    }

    /// 属性 `of` の配列の番地。
    fn vertex_attribute_place(&self, Ask { of, name }: Ask) -> Result<u32, GlError> {
        let attribute = self.arrays.asked(of)?;
        if name == POINTER { Ok(attribute.track.at) } else { Err(GlError::InvalidEnum) }
    }
}

/// `glGetVertexAttrib{i,f,d}v(index, pname, params)`。
///
/// # 契約
/// - 拒む: 番号が最大以上は GL_INVALID_VALUE、知らない名前は GL_INVALID_ENUM (どちらも初めの値に 0 を書く)、番号 0 の今の値は
///   GL_INVALID_OPERATION (何も書かない)
/// - 後: 値を型 `T` で書く @test(sake::guests gl2attribget::the_default_host_matches_windows)
pub fn get_vertex_attrib<T: Written>(mut state: View<'_>, (GlEnum(index), GlEnum(name), out): (GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    // 互換パックは、番号か名前で断るとき、初めの値に 0 を書く。
    let values = state.act(|context, _| match context.vertex_attribute(Ask { of: index, name }) {
        Err(error @ (GlError::InvalidValue | GlError::InvalidEnum)) => {
            context.record(error);
            Ok(vec![Value::Int(0)])
        }
        answered => answered,
    });
    state.store::<T>(out, values)
}

/// `glGetVertexAttribPointerv(index, pname, pointer)`。
///
/// # 契約
/// - 拒む: 番号が最大以上は GL_INVALID_VALUE、名前が配列の番地でなければ GL_INVALID_ENUM
/// - 後: 配列の番地を書く @test(sake::guests gl2attribget::the_default_host_matches_windows)
pub fn get_vertex_attrib_pointer(mut state: View<'_>, (GlEnum(index), GlEnum(name), out): (GlEnum, GlEnum, WordOut)) -> Result<Answer, Halt> {
    let place = state.act(|context, _| context.vertex_attribute_place(Ask { of: index, name }));
    state.put(out.at(), place.map(|place| out.encoded(place).to_vec()))
}

#[cfg(test)]
mod tests;
