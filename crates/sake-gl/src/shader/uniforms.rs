//! 一様変数の場所と値 (GL 2.0)。場所はリンクした組の一様変数の番号で、値はプログラムごとに持ち、リンクし直すと 0 に戻る。
//! 測ったことは guest/gl2uniform.golden。

pub mod calls;

use sake_glsl::{Built, Kind, Uniform};
use sake_num::{Absent, OrAbsent};
use sake_save::Save;

use super::Shaders;
use super::places::{located, targeted};
use crate::context::Context;
use crate::error::GlError;
use crate::shared::Shared;

/// 一様変数に置く値の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Shape {
    /// 小数の 1 から 4 個。
    Floats(usize),
    /// 整数の 1 から 4 個。
    Integers(usize),
    /// `columns` 列 `rows` 行の行列。`by_rows` なら行の順に並んでいる。
    Matrix {
        /// 列の数。
        columns: u8,
        /// 行の数。
        rows: u8,
        /// 行の順。
        by_rows: bool,
    },
}

/// 固定の行列の名前か。値は描くときの行列で、場所は無い。
pub(crate) fn fixed(name: &[u8]) -> bool {
    name == sake_glsl::TEXTURE_MATRIX.0.as_bytes() || sake_glsl::MATRICES.iter().any(|(matrix, _)| matrix.as_bytes() == name)
}

/// 読む組の数の上限。配列の一様変数はこれより長くないので、後ろの組は置く所が無い。
const MOST: i32 = 256;

/// 一様変数に置くもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Put {
    /// 場所。-1 は何もしない。
    pub location: i32,
    /// 値の形。
    pub shape: Shape,
    /// 値の組の数。
    pub count: i32,
    /// 値の語。組の順。
    pub words: Vec<u32>,
}

impl Put {
    /// 場所 `location` に、引数で渡された小数を置くもの。
    ///
    /// # 契約
    /// - 後: 一組の小数 @test(uniforms_hold_what_was_put)
    #[must_use]
    pub fn floats<const N: usize>(location: i32, values: [f32; N]) -> Put {
        let words = values.map(f32::to_bits).to_vec();
        Put { location, shape: Shape::Floats(N), count: 1, words }
    }

    /// 番地で渡す値の、読む語の数。置く所が無ければ 0。配列の一様変数は [`MOST`] 組より長くない。
    ///
    /// # 契約
    /// - 後: 組の数と一組の語の数の積。場所 -1 と負の数は 0 @test(uniforms_read_only_what_an_array_holds)
    #[must_use]
    pub fn needed(&self) -> u32 {
        let each = match self.shape {
            // 一組の小数は 4 個まで。
            Shape::Floats(1) | Shape::Integers(1) => 1,
            Shape::Floats(2) | Shape::Integers(2) => 2,
            Shape::Floats(3) | Shape::Integers(3) => 3,
            Shape::Floats(_) | Shape::Integers(_) => 4,
            Shape::Matrix { columns, rows, .. } => u32::from(columns).saturating_mul(u32::from(rows)),
        };
        let groups = if self.location == -1 { 0 } else { self.count.clamp(0, MOST).unsigned_abs() };
        groups.saturating_mul(each)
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

/// 真偽に置く値。小数は 0 (負の 0 を含む) でなければ真。
const fn truth(shape: Shape, word: u32) -> bool {
    match shape {
        Shape::Floats(_) => f32::from_bits(word).abs().to_bits() != 0,
        Shape::Integers(_) | Shape::Matrix { .. } => word != 0,
    }
}

/// 場所 `place` の要素が有効か。一覧が無ければ、どれも有効とする。
fn read(built: &Built, place: usize) -> bool {
    let Some(active) = &built.active else { return true };
    targeted(&built.uniforms, place).is_some_and(|target| {
        let element = target.uniform.places().saturating_sub(target.left);
        active.uniforms.iter().any(|listed| listed.name == target.uniform.name && element < listed.size.map(usize::from).absent(Absent::NotFound, 1))
    })
}

/// 行の順なら並べ替えた、`columns` 列 `rows` 行の行列の列。列の使わない成分は 0。
fn laid(words: &[u32], (columns, rows): (u8, u8), by_rows: bool) -> Vec<[u32; 4]> {
    let (columns, rows) = (usize::from(columns), usize::from(rows));
    let at = |column: usize, row: usize| {
        let index = if by_rows { row.saturating_mul(columns).saturating_add(column) } else { column.saturating_mul(rows).saturating_add(row) };
        words.get(index).copied().filter(|_| row < rows).absent(Absent::PastEnd, 0)
    };
    (0..columns).map(|column| [at(column, 0), at(column, 1), at(column, 2), at(column, 3)]).collect()
}

impl Shaders {
    /// 一様変数 `name` の場所 (glGetUniformLocation)。配列の要素は `name[3]` の形。無い名前と固定の行列は -1。
    ///
    /// # 契約
    /// - 拒む: リンクできていないプログラムは GL_INVALID_OPERATION
    /// - 後: [`Shaders::place_uniform`] に渡せる番号 @test(uniforms_hold_what_was_put)
    pub(crate) fn uniform_location(&mut self, program: u32, name: &[u8]) -> Result<i32, GlError> {
        let linked = self.program(program)?.linked.as_ref().ok_or(GlError::InvalidOperation)?;
        let found = linked.built.as_ref().and_then(|built| located(&built.uniforms, name).filter(|&place| read(built, place)));
        Ok(found.and_then(|at| i32::try_from(at).ok()).absent(Absent::NotFound, -1))
    }

    /// 使っているプログラム `program` の一様変数に値を置く (glUniform)。
    ///
    /// # 契約
    /// - 拒む: プログラムが 0、知らない場所、型に合わない形、配列でない所への二組以上は GL_INVALID_OPERATION、数が負なら GL_INVALID_VALUE
    /// - 後: その場所からの要素のレジスタだけが変わる。配列の後ろにはみ出す組は捨てる。場所 -1 と数 0 は何もしない @test(uniforms_hold_what_was_put)
    /// - 失敗: 何も変えない @test(uniforms_hold_what_was_put)
    pub(crate) fn place_uniform(&mut self, program: u32, put: &Put) -> Result<(), GlError> {
        if program == 0 {
            return Err(GlError::InvalidOperation);
        }
        let linked = self.program(program)?.linked.as_mut().ok_or(GlError::InvalidOperation)?;
        let count = usize::try_from(put.count).map_err(|_| GlError::InvalidValue)?;
        if put.location == -1 {
            return Ok(());
        }
        let built = linked.built.as_ref().ok_or(GlError::InvalidOperation)?;
        let place = usize::try_from(put.location).map_err(|_| GlError::InvalidOperation)?;
        let target = targeted(&built.uniforms, place).ok_or(GlError::InvalidOperation)?;
        let Uniform { name, kind, length } = target.uniform;
        let fits = match put.shape {
            // 整数には小数を置けない。真偽には置ける。
            Shape::Floats(count) => kind.shape().is_none() && !matches!(kind.base(), Kind::Int) && *kind != Kind::Sampler2D && usize::from(kind.components()) == count,
            // 整数を置けるのは、テクスチャの単位を選ぶ `sampler2D` と、整数と真偽。
            Shape::Integers(count) => (*kind == Kind::Sampler2D || matches!(kind.base(), Kind::Int | Kind::Bool)) && usize::from(kind.components()) == count,
            Shape::Matrix { columns, rows, .. } => kind.shape() == Some((columns, rows)),
        };
        if fixed(name) || !fits || (length.is_none() && count > 1) {
            return Err(GlError::InvalidOperation);
        }
        let size = usize::from(kind.components());
        let mut made = Vec::new();
        for words in put.words.chunks_exact(size).take(count.min(target.left)) {
            match put.shape {
                Shape::Matrix { columns, rows, by_rows } => made.extend(laid(words, (columns, rows), by_rows)),
                Shape::Floats(_) | Shape::Integers(_) => {
                    let mut one = [0; 4];
                    for (part, &word) in one.iter_mut().zip(words) {
                        *part = if kind.base() == Kind::Bool { u32::from(truth(put.shape, word)) } else { word };
                    }
                    made.push(one);
                }
            }
        }
        for (held, made) in linked.values.iter_mut().skip(target.register).zip(made) {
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
            (0x8b30, "uniform vec4 shade;\nuniform float level;\nuniform vec2 pairs[3];\nvoid main() { gl_FragColor = shade * level + vec4(pairs[2], pairs[0]); }"),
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
        fn uniforms_read_only_what_an_array_holds(location in -1i32..4, count in any::<i32>(), columns in 2u8..5, rows in 2u8..5) {
            let put = Put { location, shape: Shape::Matrix { columns, rows, by_rows: false }, count, words: Vec::new() };
            let groups = u32::try_from(count.clamp(0, 256)).unwrap();
            prop_assert_eq!(put.needed(), if location == -1 { 0 } else { groups.saturating_mul(u32::from(columns)).saturating_mul(u32::from(rows)) });
        }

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
                (shade, Shape::Integers(1), 1, Err(GlError::InvalidOperation)),
                (shade, Shape::Floats(4), 2, Err(GlError::InvalidOperation)),
                (shade, Shape::Floats(4), -1, Err(GlError::InvalidValue)),
                (1000, Shape::Floats(1), 1, Err(GlError::InvalidOperation)),
                (-1, Shape::Floats(1), 1, Ok(())),
                (shade, Shape::Floats(4), 0, Ok(())),
            ] {
                prop_assert_eq!(shaders.place_uniform(program, &Put { location, shape, count, words: words.to_vec() }), wanted);
                prop_assert_eq!(held(&mut shaders), zero.clone());
            }
            shaders.place_uniform(program, &Put { location: turn, shape: Shape::Matrix { columns: 4, rows: 4, by_rows: rows }, count: 1, words: words.to_vec() }).unwrap();
            let made = held(&mut shaders);
            let (flat, second) = (made.concat(), words.get(if rows { 4 } else { 1 }));
            prop_assert_eq!(flat.get(1), second);
            shaders.place_uniform(program, &Put { location: level, shape: Shape::Floats(1), count: 1, words: words.to_vec() }).unwrap();
            prop_assert_eq!(held(&mut shaders).concat().len(), made.concat().len());
            // 配列の後ろの要素からは、残りの要素だけが変わる。
            let [first, named, second, past] = [&b"pairs"[..], b"pairs[0]", b"pairs[1]", b"pairs[3]"].map(|name| shaders.uniform_location(program, name).unwrap());
            prop_assert_eq!((named, past), (first, -1));
            let before = held(&mut shaders);
            shaders.place_uniform(program, &Put { location: second, shape: Shape::Floats(2), count: 8, words: words.to_vec() }).unwrap();
            let after = held(&mut shaders);
            prop_assert_eq!(after.iter().zip(&before).filter(|(one, other)| one != other).count() <= 2, true);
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
