//! 一様変数の場所と値 (GL 2.0)。場所はリンクした組の一様変数の番号で、値はプログラムごとに持ち、リンクし直すと 0 に戻る。
//! 測ったことは guest/gl2uniform.golden。

use sake_glsl::Kind;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;

use super::Shaders;
use crate::context::Context;
use crate::error::GlError;
use crate::shared::Shared;

/// 変換の行列を持つ一様変数の名前。値は描くときの行列で、場所は無い。
pub(crate) const TRANSFORM: &[u8] = b"gl_ModelViewProjectionMatrix";

/// 型の使う定数のレジスタの数。
pub(crate) const fn registers(kind: Kind) -> usize {
    match kind {
        Kind::Mat4 => 4,
        Kind::Int | Kind::Float | Kind::Vec2 | Kind::Vec3 | Kind::Vec4 => 1,
    }
}

/// 型を作る小数の数。
const fn floats(kind: Kind) -> usize {
    match kind {
        Kind::Int | Kind::Float => 1,
        Kind::Vec2 => 2,
        Kind::Vec3 => 3,
        Kind::Vec4 => 4,
        Kind::Mat4 => 16,
    }
}

/// 一様変数に置く値の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Shape {
    /// 小数の 1 から 4 個。
    Floats(usize),
    /// 整数。読める型の一様変数には置けない。
    Integers,
    /// 4×4 の行列。`rows` なら行の順に並んでいる。
    Matrix {
        /// 行の順。
        rows: bool,
    },
}

/// 一様変数に置くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Put {
    /// 場所。-1 は何もしない。
    pub location: i32,
    /// 値の形。
    pub shape: Shape,
    /// 値の組の数。
    pub count: i32,
    /// 値の語。使わない所は 0。
    pub words: [u32; 16],
}

impl Put {
    /// 場所 `location` に、引数で渡された小数を置くもの。
    ///
    /// # 契約
    /// - 後: 一組の小数 @test(uniforms_hold_what_was_put)
    #[must_use]
    pub fn floats<const N: usize>(location: i32, values: [f32; N]) -> Put {
        let mut words = [0; 16];
        for (word, value) in words.iter_mut().zip(values) {
            *word = value.to_bits();
        }
        Put { location, shape: Shape::Floats(N), count: 1, words }
    }
}

impl Context {
    /// 使っているプログラムの一様変数に置く (glUniform)。誤りは文脈に残す。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間は GL_INVALID_OPERATION。他は [`Shaders::place_uniform`] の通り
    /// - 後: 置けたときは値が変わる @test(uniforms_hold_what_was_put)
    pub fn place_uniform(&mut self, shared: &mut Shared, put: &Put) {
        if let Err(error) = self.outside().and_then(|()| shared.shaders.place_uniform(self.program, put)) {
            self.record(error);
        }
    }

    /// 使うプログラムを変える (glUseProgram)。誤りは文脈に残す。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間と、リンクできていないプログラムは GL_INVALID_OPERATION、無い名前は GL_INVALID_VALUE
    /// - 後: 変えられたときは、この文脈のプログラムは `name` @test(uniforms_hold_what_was_put)
    pub fn use_program(&mut self, shared: &mut Shared, name: u32) {
        match self.outside().and_then(|()| shared.shaders.switch(self.program, name)) {
            Ok(()) => self.program = name,
            Err(error) => self.record(error),
        }
    }
}

/// 行の順なら並べ替えた、行列の四つの列。
fn columns(words: &[u32], rows: bool) -> [[u32; 4]; 4] {
    let at = |column: usize, row: usize| {
        let index = if rows { row.saturating_mul(4).saturating_add(column) } else { column.saturating_mul(4).saturating_add(row) };
        words.get(index).copied().absent(Absent::PastEnd, 0)
    };
    [0, 1, 2, 3].map(|column| [at(column, 0), at(column, 1), at(column, 2), at(column, 3)])
}

impl Shaders {
    /// 一様変数 `name` の場所 (glGetUniformLocation)。無い名前と固定の行列は -1。
    ///
    /// # 契約
    /// - 拒む: リンクできていないプログラムは GL_INVALID_OPERATION
    /// - 後: [`Shaders::place_uniform`] に渡せる番号 @test(uniforms_hold_what_was_put)
    pub(crate) fn uniform_location(&mut self, program: u32, name: &[u8]) -> Result<i32, GlError> {
        let linked = self.program(program)?.linked.as_ref().ok_or(GlError::InvalidOperation)?;
        let found = linked.built.as_ref().and_then(|built| built.uniforms.iter().position(|(held, _)| held.as_slice() == name && held.as_slice() != TRANSFORM));
        Ok(found.and_then(|at| i32::try_from(at).ok()).absent(Absent::NotFound, -1))
    }

    /// 使っているプログラム `program` の一様変数に値を置く (glUniform)。
    ///
    /// # 契約
    /// - 拒む: プログラムが 0、知らない場所、型に合わない形、配列でない所への二組以上は GL_INVALID_OPERATION、数が負なら GL_INVALID_VALUE
    /// - 後: その一様変数のレジスタだけが変わる。場所 -1 と数 0 は何もしない @test(uniforms_hold_what_was_put)
    /// - 失敗: 何も変えない @test(uniforms_hold_what_was_put)
    pub(crate) fn place_uniform(&mut self, program: u32, put: &Put) -> Result<(), GlError> {
        if program == 0 {
            return Err(GlError::InvalidOperation);
        }
        let linked = self.program(program)?.linked.as_mut().ok_or(GlError::InvalidOperation)?;
        if put.count < 0 {
            return Err(GlError::InvalidValue);
        }
        if put.location == -1 {
            return Ok(());
        }
        let built = linked.built.as_ref().ok_or(GlError::InvalidOperation)?;
        let index = usize::try_from(put.location).map_err(|_| GlError::InvalidOperation)?;
        let (name, kind) = built.uniforms.get(index).ok_or(GlError::InvalidOperation)?;
        let fits = match put.shape {
            Shape::Floats(count) => *kind != Kind::Mat4 && floats(*kind) == count,
            Shape::Integers => false,
            Shape::Matrix { .. } => *kind == Kind::Mat4,
        };
        if name.as_slice() == TRANSFORM || !fits || put.count > 1 {
            return Err(GlError::InvalidOperation);
        }
        if put.count == 0 {
            return Ok(());
        }
        let start = built.uniforms.iter().take(index).fold(0_usize, |sum, (_, kind)| sum.saturating_add(registers(*kind)));
        let made = match put.shape {
            Shape::Matrix { rows } => columns(&put.words, rows).to_vec(),
            Shape::Floats(_) | Shape::Integers => {
                let mut one = [0; 4];
                for (part, word) in one.iter_mut().zip(put.words) {
                    *part = word;
                }
                vec![one]
            }
        };
        for (held, made) in linked.values.iter_mut().skip(start).zip(made) {
            *held = made;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_geom::Size;

    use super::{Put, Shape};
    use crate::context::Context;
    use crate::error::GlError;
    use crate::format::Number;
    use crate::shared::Shared;
    use crate::shader::Shaders;

    /// 行列と、ベクトルと、小数の一様変数を持つプログラム。
    fn linked() -> (Shaders, u32) {
        let mut shaders = Shaders::default();
        let program = shaders.program_made();
        for (word, source) in [
            (0x8b31, "uniform mat4 turn;\nvoid main() { gl_Position = turn * gl_Vertex; }"),
            (0x8b30, "uniform vec4 shade;\nuniform float level;\nvoid main() { gl_FragColor = shade * level; }"),
        ] {
            let shader = shaders.shader_made(word).unwrap();
            shaders.shader(shader).unwrap().source = source.into();
            shaders.compile(shader).unwrap();
            shaders.attach(program, shader).unwrap();
        }
        shaders.link_up(program).unwrap();
        (shaders, program)
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(16))]

        #[test]
        fn uniforms_hold_what_was_put(words in proptest::array::uniform16(any::<u32>()), rows in any::<bool>()) {
            let (mut shaders, program) = linked();
            let [turn, shade, level] = [&b"turn"[..], b"shade", b"level"].map(|name| shaders.uniform_location(program, name).unwrap());
            prop_assert!(turn >= 0 && shade >= 0 && level >= 0);
            prop_assert_eq!(shaders.uniform_location(program, b"nothing"), Ok(-1));
            let held = |shaders: &mut Shaders| shaders.program(program).unwrap().linked.as_ref().unwrap().values.clone();
            let zero = held(&mut shaders);
            // 合わない呼び方は何も変えない。
            for (location, shape, count, wanted) in [
                (level, Shape::Floats(4), 1, Err(GlError::InvalidOperation)),
                (shade, Shape::Integers, 1, Err(GlError::InvalidOperation)),
                (shade, Shape::Floats(4), 2, Err(GlError::InvalidOperation)),
                (shade, Shape::Floats(4), -1, Err(GlError::InvalidValue)),
                (1000, Shape::Floats(1), 1, Err(GlError::InvalidOperation)),
                (-1, Shape::Floats(1), 1, Ok(())),
                (shade, Shape::Floats(4), 0, Ok(())),
            ] {
                prop_assert_eq!(shaders.place_uniform(program, &Put { location, shape, count, words }), wanted);
                prop_assert_eq!(held(&mut shaders), zero.clone());
            }
            shaders.place_uniform(program, &Put { location: turn, shape: Shape::Matrix { rows }, count: 1, words }).unwrap();
            let made = held(&mut shaders);
            let (flat, second) = (made.concat(), words.get(if rows { 4 } else { 1 }));
            prop_assert_eq!(flat.get(1), second);
            shaders.place_uniform(program, &Put { location: level, shape: Shape::Floats(1), count: 1, words }).unwrap();
            prop_assert_eq!(held(&mut shaders).concat().len(), made.concat().len());
            shaders.link_up(program).unwrap();
            prop_assert_eq!(held(&mut shaders), zero);
            let mut context = Context::new(Number::new(1).unwrap().format(), Size { width: 4, height: 4 });
            let mut shared = Shared { shaders, ..Shared::default() };
            context.use_program(&mut shared, program);
            context.place_uniform(&mut shared, &Put::floats(level, [1.5]));
            prop_assert_eq!(context.program, program);
            prop_assert_eq!(held(&mut shared.shaders).concat().iter().filter(|word| **word == 1.5f32.to_bits()).count(), 1);
        }
    }
}
