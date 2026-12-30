//! 切り出した処理 ([`sake_gl::view::View`]) の借りる状態。

use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gl::view::View;

use super::Opengl32;

/// 今の文脈と、ゲストのメモリ。
///
/// # 契約
/// - 後: 呼んだスレッドの今の文脈 (無ければ `None`) @test(sake::guests gl2frame::the_default_host_matches_windows)
pub(super) fn view<'a>(ctx: &'a mut Ctx<'_, '_, Opengl32>) -> View<'a> {
    let (thread, process) = (ctx.thread(), ctx.process());
    let (dll, _, _, env) = ctx.layers();
    View { current: dll.driver.current_state(thread), guest: Guest::new(env, process) }
}

/// ゲストのメモリ。
///
/// # 契約
/// - 後: 呼んだプロセスのメモリ @test(sake::guests gluquad::the_default_host_matches_windows)
pub(super) fn guest<'a>(ctx: &'a mut Ctx<'_, '_, Opengl32>) -> Guest<'a> {
    let process = ctx.process();
    let (_, _, _, env) = ctx.layers();
    Guest::new(env, process)
}
