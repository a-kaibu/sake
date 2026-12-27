//! 複数のテクスチャの座標の関数 (glMultiTexCoord と glClientActiveTexture)。ドライバーのある機械の OpenGL だけが持つ。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::GlEnum;
use sake::win::ctx::{Ctx, Then};
use sake::win::abi::Layout;
use sake_gl::command::Command;
use sake_gl::component::Component;
use sake_gl::context::Context;
use sake_gl::error::GlError;

use super::Opengl32;
use super::orders::submit;
use super::commands::current;

/// 単位の語 `target` の座標を、引数の値にする呼び出し。
///
/// # 契約
/// - 後: 足りない成分は (0, 0, 0, 1) のもの @test(sake::guests gl2multi::the_default_host_matches_windows)
pub(super) fn given<T: Component, const N: usize>(Then((target,), values): Then<(GlEnum,), [T; N]>) -> Command {
    Command::multi_tex_coord(target.0, &values.map(Component::number))
}

/// 単位の語 `target` の座標を、番地 `at` の先の値にする。
///
/// # 契約
/// - 後: [`given`] と同じ @test(sake::guests gl2multi::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読めない番地は access violation の答え
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, Va)) -> Result<Reply, End>)]
pub(super) fn behind<T: Component, const N: usize>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(target), at): (GlEnum, Va)) -> Result<Reply, End>
where
    [T; N]: Layout,
{
    if !current(ctx) {
        return Ok(Reply::Return(0));
    }
    match ctx.read_or_raise::<[T; N]>(at)? {
        Ok(values) => submit(ctx, Command::multi_tex_coord(target, &values.map(Component::number)).into()),
        Err(reply) => Ok(reply),
    }
}

/// glClientActiveTexture。
///
/// # 契約
/// - 拒む: 単位の外の語は [`GlError::InvalidEnum`]
/// - 後: 座標の配列の呼び出しが、その単位を向く @test(sake::guests gl2multi::the_default_host_matches_windows)
pub(super) fn client_active(context: &mut Context, (GlEnum(unit),): (GlEnum,)) -> Result<(), GlError> {
    context.arrays.point_unit(unit)
}
