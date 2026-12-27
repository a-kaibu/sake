//! glUseProgram と glUniform。表示リストに取っておけるので、引数を [`Order`] にして渡す。

use sake::end::End;
use sake::win::Reply;
use sake::win::args::{GlEnum, GlInt};
use sake::win::ctx::{Ctx, Then};
use sake::guest::Va;
use sake_gl::order::Order;
use sake_gl::shader::uniforms::{Put, Shape};

use super::Opengl32;
use super::orders::submit;
use super::texnames::words_at;
use sake_gl::memory::Batch;

/// `glUseProgram(program)`。
///
/// # 契約
/// - 後: [`Order::UseProgram`] を渡す @test(sake::guests gl2program::the_default_host_matches_windows)
pub(super) fn gl_use_program(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(name),): (GlEnum,)) -> Result<Reply, End> {
    submit(ctx, Order::UseProgram(name))
}

/// 小数を引数で渡す `glUniform`。
///
/// # 契約
/// - 後: [`Order::Uniform`] @test(sake::guests gl2uniform::the_default_host_matches_windows)
pub(super) fn floats<const N: usize>(Then((location,), values): Then<(GlInt,), [f32; N]>) -> Order {
    Order::Uniform(Put::floats(location.0, values))
}

/// 番地 `from` の値の組を置く。読むのは置く先があるときだけ。
fn read_behind(ctx: &mut Ctx<'_, '_, Opengl32>, mut put: Put, from: Va) -> Result<Reply, End> {
    let count = put.needed();
    if count != 0 {
        match words_at(ctx, from, Batch { start: 0, count })? {
            Ok(words) => put.words = words,
            Err(reply) => return Ok(reply),
        }
    }
    submit(ctx, Order::Uniform(put))
}

/// 値を番地で渡す、小数の `glUniform`。
///
/// # 契約
/// - 後: [`Order::Uniform`] を渡す @test(sake::guests gl2uniform::the_default_host_matches_windows)
pub(super) fn behind<const N: usize>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlInt(location), GlInt(count), from): (GlInt, GlInt, Va)) -> Result<Reply, End> {
    read_behind(ctx, Put { location, shape: Shape::Floats(N), count, words: Vec::new() }, from)
}

/// `glUniform1i(location, v0)`。
///
/// # 契約
/// - 後: `sampler2D` の一様変数にだけ置ける @test(sake::guests gl2texture::the_default_host_matches_windows)
pub(super) fn integer(ctx: &mut Ctx<'_, '_, Opengl32>, (GlInt(location), GlInt(value)): (GlInt, GlInt)) -> Result<Reply, End> {
    submit(ctx, Order::Uniform(Put { location, shape: Shape::Integers, count: 1, words: vec![value.cast_unsigned()] }))
}

/// `glUniform1iv(location, count, value)`。
///
/// # 契約
/// - 後: 小数の一様変数には置けない @test(sake::guests gl2uniform::the_default_host_matches_windows)
pub(super) fn integers_behind(ctx: &mut Ctx<'_, '_, Opengl32>, (GlInt(location), GlInt(count), from): (GlInt, GlInt, Va)) -> Result<Reply, End> {
    read_behind(ctx, Put { location, shape: Shape::Integers, count, words: Vec::new() }, from)
}

/// `glUniformMatrix{2,3,4}fv(location, count, transpose, value)`。
///
/// # 契約
/// - 後: 行列の一様変数に置く。`transpose` は下のバイトだけを見る @test(sake::guests gl2matrix::the_default_host_matches_windows)
pub(super) fn matrix<const ORDER: u8>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlInt(location), GlInt(count), GlEnum(transpose), from): (GlInt, GlInt, GlEnum, Va)) -> Result<Reply, End> {
    let rows = transpose & 0xff != 0;
    read_behind(ctx, Put { location, shape: Shape::Matrix { order: ORDER, rows }, count, words: Vec::new() }, from)
}
