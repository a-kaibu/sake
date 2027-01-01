//! 描画の文脈の関数の表の行と、状態の借り方と、DC を尋ねる頼みの運び方。

use core::fmt::Debug;

use sake_gl::format::List;
use sake_gl::driver::calls::{self, AimOf, Aimed, CreateContext, MakeCurrent, Wgl};
use sake_gl::driver::surfacing::{Surfaced, Surfacing};
use sake_save::Save;

use sake::end::End;
use sake::run::OpenGl;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};

use super::{Opengl32, needs};

/// 文脈の関数。
pub static APIS: [Api; 7] = [
    api!(Opengl32, "wglCopyContext", narrow pure(wgl) calls::copy_context),
    api!(Opengl32, "wglCreateContext", narrow step(wgl) Aimed<CreateContext>),
    api!(Opengl32, "wglDeleteContext", narrow pure(wgl) calls::delete_context),
    api!(Opengl32, "wglGetCurrentContext", narrow pure(wgl) calls::get_current_context),
    api!(Opengl32, "wglGetCurrentDC", narrow pure(wgl) calls::get_current_dc),
    api!(Opengl32, "wglMakeCurrent", narrow step(wgl) Aimed<MakeCurrent>),
    api!(Opengl32, "wglShareLists", narrow pure(wgl) calls::share_lists),
];

/// opengl32 の状態と、呼んだスレッド。
///
/// # 契約
/// - 後: 呼んだスレッドと、機械の OpenGL の版とゲストのメモリ @test(sake::guests wglctx::the_default_host_matches_windows)
pub(super) fn wgl<'a>(ctx: &'a mut Ctx<'_, '_, Opengl32>) -> Wgl<'a> {
    let (thread, process, exact) = (ctx.thread(), ctx.process(), ctx.core().opengl == OpenGl::Driver);
    let loaded = ctx.view().table_loaded("opengl32");
    let (dll, _, _, env) = ctx.layers();
    dll.driver.list = List::of(exact);
    Wgl { driver: &mut dll.driver, thread, exact, loaded, guest: Guest::new(env, process) }
}

impl Carry<Opengl32> for AimOf {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Opengl32>, keep: Keep<N>) -> Result<Carried<Self::Reply, N>, End> {
        Ok(Carried::Now(needs::target(ctx, self.0).ok(), keep))
    }

    fn received(_arrived: Arrived<'_>) -> Result<Self::Reply, End> {
        Err(state("DC を尋ねる頼みは、その場で済む"))
    }
}

/// 面の頼みに答える。
///
/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`
/// - 後: 頼みの答え @test(sake::guests gldib::the_default_host_matches_windows)
pub(super) fn surfaced(ctx: &mut Ctx<'_, '_, Opengl32>, asked: Surfacing) -> Result<Surfaced, End> {
    Ok(match asked {
        Surfacing::Aim(dc) => Surfaced::Aim(needs::target(ctx, dc).ok()),
        Surfacing::Read { api, dc, rows } => Surfaced::Rows(needs::target_rows(ctx, api, dc, rows)?),
        Surfacing::Write { api, dc, first, rows } => {
            needs::put_target_rows(ctx, api, dc, first, &rows)?;
            Surfaced::Written
        }
        Surfacing::Cells { dc, format } => Surfaced::Cells(needs::cells(ctx, dc, format)),
        Surfacing::Fail(error) => {
            ctx.set_last_error(error)?;
            Surfaced::Written
        }
    })
}

impl Carry<Opengl32> for Surfacing {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Opengl32>, keep: Keep<N>) -> Result<Carried<Self::Reply, N>, End> {
        Ok(Carried::Now(surfaced(ctx, self)?, keep))
    }

    fn received(_arrived: Arrived<'_>) -> Result<Self::Reply, End> {
        Err(state("面の頼みは、その場で済む"))
    }
}
