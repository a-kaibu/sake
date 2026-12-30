//! 一様変数の値の読み出し (glGetUniform{f,i}v)。

use sake_glsl::{Kind, Uniform};
use sake_num::{Absent, OrAbsent as _};

use super::Shaders;
use super::places::targeted;
use super::uniforms::TRANSFORM;
use crate::error::GlError;
use crate::value::Value;

/// レジスタ `values` の `register` から始まる、型 `kind` の一つの要素の成分。行列は列ごとに一つのレジスタを持つ。
fn element(values: &[[u32; 4]], register: usize, kind: Kind) -> Vec<Value> {
    let columns = usize::from(kind.registers());
    // 行列の一つの列は辺の長さ、他は全ての成分。
    let rows = usize::from(kind.order().absent(Absent::Unset, kind.components()));
    let mut made = Vec::new();
    for column in values.iter().skip(register).take(columns) {
        for &word in column.iter().take(rows) {
            made.push(match kind {
                Kind::Int | Kind::Bool | Kind::Sampler2D => Value::Int(word.cast_signed()),
                Kind::Float | Kind::Vec2 | Kind::Vec3 | Kind::Vec4 | Kind::Mat2 | Kind::Mat3 | Kind::Mat4 => Value::Wrapped(f32::from_bits(word)),
            });
        }
    }
    made
}

impl Shaders {
    /// プログラム `program` の場所 `location` の一様変数の値。
    ///
    /// # 契約
    /// - 拒む: 無いプログラムは GL_INVALID_VALUE、シェーダー・リンクできていないプログラム・知らない場所は GL_INVALID_OPERATION
    /// - 後: 場所の要素の成分の数だけの値 @test(uniform_values_are_read_back)
    pub(super) fn uniform_value(&mut self, program: u32, location: i32) -> Result<Vec<Value>, GlError> {
        let linked = self.program(program)?.linked.as_ref().ok_or(GlError::InvalidOperation)?;
        let built = linked.built.as_ref().ok_or(GlError::InvalidOperation)?;
        let place = usize::try_from(location).map_err(|_| GlError::InvalidOperation)?;
        let target = targeted(&built.uniforms, place).ok_or(GlError::InvalidOperation)?;
        let Uniform { name, kind, length: _ } = target.uniform;
        if name.as_slice() == TRANSFORM {
            return Err(GlError::InvalidOperation);
        }
        Ok(element(&linked.values, target.register, *kind))
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{element, Kind, Shaders, Value};
    use crate::error::GlError;

    proptest! {
        /// 要素の成分は型の数だけで、知らないプログラムと場所は断る。
        #[test]
        fn uniform_values_are_read_back(words in proptest::array::uniform4(any::<[u32; 4]>()), program in 0u32..4, location in -2i32..4) {
            for kind in [Kind::Int, Kind::Float, Kind::Vec3, Kind::Mat2, Kind::Mat3, Kind::Mat4] {
                prop_assert_eq!(element(&words, 0, kind).len(), usize::from(kind.components()));
            }
            prop_assert_eq!(element(&words, 1, Kind::Int), vec![Value::Int(words[1][0].cast_signed())]);
            prop_assert_eq!(Shaders::default().uniform_value(program, location), Err(GlError::InvalidValue));
        }
    }
}
