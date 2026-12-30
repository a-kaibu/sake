//! 描画の文脈の関数の表の行と、状態の借り方と、DC を尋ねる頼みの運び方。

use core::fmt::Debug;

use sake_gl::driver::calls::{self, AimOf, CreateContext, MakeCurrent, Wgl};
use sake_save::Save;

use sake::end::End;
use sake::run::OpenGl;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};

use super::{Opengl32, needs};

pub(super) use sake_gl::driver::Stage;

/// 文脈の関数。
pub static APIS: [Api; 7] = [
    api!(Opengl32, "wglCopyContext", narrow pure(wgl) calls::copy_context),
    api!(Opengl32, "wglCreateContext", narrow step(wgl) CreateContext),
    api!(Opengl32, "wglDeleteContext", narrow pure(wgl) calls::delete_context),
    api!(Opengl32, "wglGetCurrentContext", narrow pure(wgl) calls::get_current_context),
    api!(Opengl32, "wglGetCurrentDC", narrow pure(wgl) calls::get_current_dc),
    api!(Opengl32, "wglMakeCurrent", narrow step(wgl) MakeCurrent),
    api!(Opengl32, "wglShareLists", narrow pure(wgl) calls::share_lists),
];

/// opengl32 の状態と、呼んだスレッド。
///
/// # 契約
/// - 後: 呼んだスレッドと、機械の OpenGL の版 @test(sake::guests wglctx::the_default_host_matches_windows)
pub(super) fn wgl<'a>(ctx: &'a mut Ctx<'_, '_, Opengl32>) -> Wgl<'a> {
    let (thread, exact) = (ctx.thread(), ctx.core().opengl == OpenGl::Driver);
    Wgl { driver: &mut ctx.dll_mut().driver, thread, exact }
}

impl Carry<Opengl32> for AimOf {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Opengl32>, keep: Keep<N>) -> Result<Carried<Self::Reply, N>, End> {
        Ok(Carried::Now(needs::target(ctx, self.0).ok(), keep))
    }

    fn received(_arrived: Arrived<'_>) -> Result<Self::Reply, End> {
        Err(state("DC を尋ねる頼みは、その場で済む"))
    }
}
