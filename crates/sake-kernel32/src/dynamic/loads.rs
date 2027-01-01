//! 読み込みと解放の決まり ([`sake_winload::loading`]) の頼みの運び方。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::kernel32::{Kernel32, needs};
use sake::win::leaf::Requests;
use sake::win::step::{Arrived, Carried, Carry, Keep, Port};
use sake_save::Save;
use sake_winfiles::whole::ReadWhole;
use sake_winload::loading::{Errand, Loading, Reply};

/// 読み込みと解放の関数の借りる状態。
pub(super) fn loads<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Loading {
    ctx
}

/// 読み込みと解放の頼みの運び手。
pub(super) struct Errands;

/// 下の運び方 `carried` の答えを、読み込みの答えに包む。
fn wrapped<R, N>(carried: Carried<R, N>, wrap: impl FnOnce(R) -> Reply) -> Carried<Reply, N> {
    match carried {
        Carried::Now(reply, keep) => Carried::Now(wrap(reply), keep),
        Carried::Later(reply) => Carried::Later(reply),
    }
}

impl Port<Kernel32, Errand> for Errands {
    fn carry<N: Save + Clone + Debug + 'static>(errand: Errand, ctx: &mut Ctx<'_, '_, Kernel32>, requests: &mut Requests<'_, '_>, keep: Keep<N>) -> Result<Carried<Reply, N>, End> {
        let reply = match errand {
            // 錠が空いたら関数を初めからやり直すので、続きは持たない。
            Errand::Enter => match needs::loader_enter(ctx)? {
                Some(wait) => return Ok(Carried::Later(wait)),
                None => Reply::Done,
            },
            Errand::Read(read) => return Ok(wrapped(read.carry(ctx, keep)?, Reply::Read)),
            Errand::Tell(invoke) => return Ok(wrapped(invoke.carry(ctx, keep)?, |returned| Reply::Told(returned.value))),
            Errand::Place(placing) => Reply::Placed(needs::place_plugs(ctx, placing)?),
            Errand::Remove(names) => {
                for name in &names {
                    needs::remove_plug(ctx, name)?;
                }
                Reply::Done
            }
            Errand::Unloaded(stem) => {
                requests.unloaded(ctx, &stem)?;
                Reply::Done
            }
            // 終えたスレッドには、答えは届かない。
            Errand::Exit(code) => return Ok(Carried::Later(needs::end_thread(ctx, requests, code)?)),
            Errand::Controls => {
                let controls = crate::manifest::common_controls(ctx)?;
                Reply::Controls(controls.measured.then_some(controls.version6))
            }
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Reply, End> {
        match arrived {
            Arrived::Whole(_) => <ReadWhole as Carry<Kernel32>>::received(arrived).map(Reply::Read),
            Arrived::Returned(..) | Arrived::Long(..) | Arrived::Woken(_) => arrived.result().map(Reply::Told),
        }
    }
}
