//! 呼び出しの一つの道: 今の文脈への呼び出し ([`Order`]) は、全てここを通って [`sake_gl::render`] が行う。面の頼みは、この場で答える。

use core::fmt::Debug;

use sake_gl::order::Order;
use sake_gl::order::perform::Perform;
use sake_gl::render::{self, Refusal, Stepped};
use sake_save::Save;

use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Halt, Keep, Step, ended};

use super::Opengl32;
use super::contexts::{surfaced, wgl};

/// 呼び出し `order` を、作っているリストに取っておき、すぐ行うものなら行う。文脈が無ければ何もしない。
///
/// # 契約
/// - 拒む: 扱わない使い方と、描く先の画素を読み書きできなければ `End`
/// - 後: 値の無い関数の答え @test(sake::guests glset::the_default_host_matches_windows) @test(sake::guests gllist::the_default_host_matches_windows)
pub(super) fn submit(ctx: &mut Ctx<'_, '_, Opengl32>, order: Order) -> Result<Reply, End> {
    let stepped = render::submit(wgl(ctx), order);
    drive(ctx, stepped)
}

/// 面の頼みに答えながら、呼び出しを終わりまで進める。
///
/// # 契約
/// - 拒む: 扱わない使い方と、描く先の画素を読み書きできなければ `End`
/// - 後: 値の無い関数の答え。読み書きできない番地は access violation @test(sake::guests glfault::the_default_host_matches_windows)
pub(super) fn drive(ctx: &mut Ctx<'_, '_, Opengl32>, mut stepped: Stepped) -> Result<Reply, End> {
    loop {
        match stepped {
            Ok(Step::Done(_)) => return Ok(Reply::Return(0)),
            Ok(Step::Ask(asked, next)) => {
                let replied = surfaced(ctx, asked)?;
                stepped = render::resume(wgl(ctx), next, replied);
            }
            Err(Refusal { halt: Halt::Fault(fault), .. }) => {
                return Ok(match ctx.or_raise(Err::<(), _>(fault)) {
                    Ok(()) => Reply::Return(0),
                    Err(reply) => reply,
                });
            }
            Err(Refusal { api, halt }) => return Err(ended(api, halt)),
        }
    }
}

impl Carry<Opengl32> for Perform {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Opengl32>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        let reply = submit(ctx, self.0)?;
        Ok(if matches!(reply, Reply::Return(0)) { Carried::Now((), keep) } else { Carried::Later(reply) })
    }

    fn received(_arrived: Arrived<'_>) -> Result<(), End> {
        Err(state("描く呼び出しの頼みは、その場で済む"))
    }
}
