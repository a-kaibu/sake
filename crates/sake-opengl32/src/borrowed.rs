//! gdi32 の SwapBuffers。gdi32 が、opengl32 を載せてから呼ぶ ([`super::entries::ENTRIES`])。

use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake_gdi32::Hgdi;

use sake_gl::surface::MAIN_PLANE;

use super::answers::Respond;
use super::paint::flip;
use super::Opengl32;

/// # 契約
/// - 拒む: 消した DC なら `End`
/// - 後: 入れ替えたら (メモリ DC はいつも) 1。裏の面の無いウィンドウは 0、形式を選んでいないウィンドウと DC でないハンドルは 0 と ERROR_INVALID_HANDLE。opengl32 が載っていなければ、呼び出しの後に状態を捨てる (guest/pixfmt.golden) @test(sake::guests pixfmt::the_default_host_matches_windows) @test(sake::guests pixopen::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hgdi,)) -> Result<Reply, End>)]
pub(super) fn swap_buffers(ctx: &mut Ctx<'_, '_, Opengl32>, (dc,): (Hgdi,)) -> Result<Reply, End> {
    let reply = flip(ctx, "SwapBuffers", (dc, MAIN_PLANE), |seen, _| seen.swap())?.reply(ctx)?;
    if !ctx.view().table_loaded("opengl32") {
        ctx.dll_mut().driver.unload();
    }
    Ok(reply)
}
