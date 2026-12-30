//! シェーダーとプログラムの関数の借りる状態。処理は [`sake_gl::shader::calls`]。

use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gl::shader::calls::Glsl;

use super::Opengl32;

/// 今の文脈と、ゲストのメモリ。
///
/// # 契約
/// - 後: 呼んだスレッドの今の文脈 (無ければ `None`) @test(sake::guests gl2program::the_default_host_matches_windows)
pub(super) fn glsl<'a>(ctx: &'a mut Ctx<'_, '_, Opengl32>) -> Glsl<'a> {
    let (thread, process) = (ctx.thread(), ctx.process());
    let (dll, _, _, env) = ctx.layers();
    Glsl { current: dll.driver.current_state(thread), guest: Guest::new(env, process) }
}
