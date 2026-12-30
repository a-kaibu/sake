//! シェーダーとプログラムの関数の借りる状態と、扱わない使い方。処理は [`sake_gl::shader::calls`]。

use sake::end::End;
use sake::win::Reply;
use sake::win::args::GlEnum;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gl::shader::Compiled;
use sake_gl::shader::calls::{self, Glsl};

use super::Opengl32;
use super::cases::Opengl32Case;
use sake::win::api::unsupported;

/// 今の文脈と、ゲストのメモリ。
///
/// # 契約
/// - 後: 呼んだスレッドの今の文脈 (無ければ `None`) @test(sake::guests gl2program::the_default_host_matches_windows)
pub(super) fn glsl<'a>(ctx: &'a mut Ctx<'_, '_, Opengl32>) -> Glsl<'a> {
    let (thread, process) = (ctx.thread(), ctx.process());
    let (dll, _, _, env) = ctx.layers();
    Glsl { current: dll.driver.current_state(thread), guest: Guest::new(env, process) }
}

/// `glCompileShader(shader)`。
///
/// # 契約
/// - 拒む: 読める書き方の外のソースは [`Opengl32Case::UnreadShader`]
/// - 後: [`calls::compile_shader`] の通り @test(sake::guests gl2program::the_default_host_matches_windows)
pub(super) fn gl_compile_shader(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(name),): (GlEnum,)) -> Result<Reply, End> {
    match calls::compile_shader(glsl(ctx), name) {
        Compiled::Answered => Ok(Reply::Return(0)),
        Compiled::Unread => Err(unsupported("glCompileShader", Opengl32Case::UnreadShader)),
    }
}
