//! glUseProgram と glUniform。表示リストに取っておけるので、引数を [`Order`] にして渡す。

use sake::end::End;
use sake::win::Reply;
use sake::win::args::{GlEnum, GlInt};
use sake::win::ctx::{Ctx, Then};
use sake::guest::Va;
use sake::win::abi::Layout;
use sake_gl::order::Order;
use sake_gl::shader::uniforms::{Put, Shape};

use super::Opengl32;
use super::orders::submit;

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

/// 番地 `from` の一組の値を置く。読むのは置く先があるときだけ (配列の一様変数は無いので一組)。
fn read_behind<const N: usize>(ctx: &mut Ctx<'_, '_, Opengl32>, mut put: Put, from: Va) -> Result<Reply, End>
where
    [u32; N]: Layout,
{
    if put.count == 1 && put.location != -1 {
        match ctx.read_or_raise::<[u32; N]>(from)? {
            Ok(values) => {
                for (word, value) in put.words.iter_mut().zip(values) {
                    *word = value;
                }
            }
            Err(reply) => return Ok(reply),
        }
    }
    submit(ctx, Order::Uniform(put))
}

/// 値を番地で渡す、小数の `glUniform`。
///
/// # 契約
/// - 後: [`Order::Uniform`] を渡す @test(sake::guests gl2uniform::the_default_host_matches_windows)
pub(super) fn behind<const N: usize>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlInt(location), GlInt(count), from): (GlInt, GlInt, Va)) -> Result<Reply, End>
where
    [u32; N]: Layout,
{
    read_behind::<N>(ctx, Put { location, shape: Shape::Floats(N), count, words: [0; 16] }, from)
}

/// `glUniform1i(location, v0)`。
///
/// # 契約
/// - 後: 小数の一様変数には置けない @test(sake::guests gl2uniform::the_default_host_matches_windows)
pub(super) fn integer(ctx: &mut Ctx<'_, '_, Opengl32>, (GlInt(location), GlInt(_)): (GlInt, GlInt)) -> Result<Reply, End> {
    submit(ctx, Order::Uniform(Put { location, shape: Shape::Integers, count: 1, words: [0; 16] }))
}

/// `glUniform1iv(location, count, value)`。
///
/// # 契約
/// - 後: 小数の一様変数には置けない @test(sake::guests gl2uniform::the_default_host_matches_windows)
pub(super) fn integers_behind(ctx: &mut Ctx<'_, '_, Opengl32>, (GlInt(location), GlInt(count), from): (GlInt, GlInt, Va)) -> Result<Reply, End> {
    read_behind::<1>(ctx, Put { location, shape: Shape::Integers, count, words: [0; 16] }, from)
}

/// `glUniformMatrix{2,3,4}fv(location, count, transpose, value)`。`WORDS` は一辺 `ORDER` の行列の語の数。
///
/// # 契約
/// - 後: 行列の一様変数に置く。`transpose` は下のバイトだけを見る @test(sake::guests gl2matrix::the_default_host_matches_windows)
pub(super) fn matrix<const ORDER: u8, const WORDS: usize>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlInt(location), GlInt(count), GlEnum(transpose), from): (GlInt, GlInt, GlEnum, Va)) -> Result<Reply, End>
where
    [u32; WORDS]: Layout,
{
    let rows = transpose & 0xff != 0;
    read_behind::<WORDS>(ctx, Put { location, shape: Shape::Matrix { order: ORDER, rows }, count, words: [0; 16] }, from)
}
