//! 汎用の頂点属性の値の呼び出し (glVertexAttrib)。ドライバーのある機械の OpenGL だけが持つ。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::Layout;
use sake::win::args::GlEnum;
use sake::win::ctx::{Ctx, Then};
use sake_gl::command::Command;
use sake_gl::component::Component;

use super::Opengl32;
use super::commands::current;
use super::orders::submit;

/// 番号 `index` の値を、引数の値にする呼び出し。
///
/// # 契約
/// - 後: 足りない成分は (0, 0, 0, 1) のもの @test(sake::guests gl2attrib::the_default_host_matches_windows)
pub(super) fn given<T: Component, const N: usize>(Then((index,), values): Then<(GlEnum,), [T; N]>) -> Command {
    Command::vertex_attribute(index.0, &values.map(Component::number))
}

/// [`given`] の、整数を 1 までの値にするもの (`glVertexAttrib4N*`)。
///
/// # 契約
/// - 後: 最も大きい整数が 1 @test(sake::guests gl2attrib::the_default_host_matches_windows)
pub(super) fn scaled<T: Component, const N: usize>(Then((index,), values): Then<(GlEnum,), [T; N]>) -> Command {
    Command::vertex_attribute(index.0, &values.map(Component::color))
}

/// 番地 `at` の先の値を `convert` で小数にして置く。
fn read_behind<T, const N: usize>(ctx: &mut Ctx<'_, '_, Opengl32>, index: u32, at: Va, convert: fn(T) -> f32) -> Result<Reply, End>
where
    [T; N]: Layout,
{
    if !current(ctx) {
        return Ok(Reply::Return(0));
    }
    match ctx.read_or_raise::<[T; N]>(at)? {
        Ok(values) => submit(ctx, Command::vertex_attribute(index, &values.map(convert)).into()),
        Err(reply) => Ok(reply),
    }
}

/// 番号 `index` の値を、番地 `at` の先の値にする。
///
/// # 契約
/// - 後: [`given`] と同じ @test(sake::guests gl2attrib::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読めない番地は access violation の答え
pub(super) fn behind<T: Component, const N: usize>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(index), at): (GlEnum, Va)) -> Result<Reply, End>
where
    [T; N]: Layout,
{
    read_behind::<T, N>(ctx, index, at, Component::number)
}

/// [`behind`] の、整数を 1 までの値にするもの (`glVertexAttrib4N*v`)。
///
/// # 契約
/// - 後: [`scaled`] と同じ @test(sake::guests gl2attrib::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読めない番地は access violation の答え
pub(super) fn scaled_behind<T: Component, const N: usize>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(index), at): (GlEnum, Va)) -> Result<Reply, End>
where
    [T; N]: Layout,
{
    read_behind::<T, N>(ctx, index, at, Component::color)
}
