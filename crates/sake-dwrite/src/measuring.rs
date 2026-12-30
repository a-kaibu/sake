//! 寸法と描画の方法 ([`sake_dwrite_core::measuring`]) に、オブジェクトの表と機械の書体を貸し、頼みを運ぶ。

use core::fmt::Debug;

use super::Dwrite;
use super::api::{aimed, works};
use super::collection::machine;
use super::compose::page_of;
use super::drawing::painted_layout;
use super::first::Work;
use super::mapchars::{fallbacks, user_tongue};
use sake::end::End;
use sake::win::Reply;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_dwrite_core::measuring::{Got, Measurer, Want};
use sake_save::Save;

/// 寸法と描画の方法に貸すオブジェクトの表と機械の表と呼び出し元のメモリ。
pub(super) fn measurer<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> Measurer<'a> {
    let (process, page) = (ctx.process(), ctx.core().code_page);
    let (dwrite, under, _, env) = ctx.layers();
    Measurer { table: dwrite, fallbacks: fallbacks(page), user: user_tongue(page), machine: machine(page), files: &under.system, page: page_of(page), guest: Guest::new(env, process) }
}

impl Carry<Dwrite> for Want {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dwrite>, keep: Keep<N>) -> Result<Carried<Got, N>, End> {
        match self {
            Self::Call { object, slot, blocks } => {
                let (target, args) = match aimed(ctx, object, slot, blocks.iter().map(|size| Arg::Block(vec![0; *size])).collect())? {
                    Ok(aimed) => aimed,
                    Err(reply) => return Ok(Carried::Later(reply)),
                };
                Ok(Carried::Later(Reply::Call(Callback { target, args, then: keep.then() })))
            }
            Self::Shaping => {
                works(ctx, Work::Shaping)?;
                Ok(Carried::Now(Got::Done, keep))
            }
            Self::Draw { this, context, renderer, origin } => painted_layout(ctx, this, context, renderer, origin).map(Carried::Later),
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<Got, End> {
        match arrived {
            Arrived::Returned(result, contents) => Ok(Got::Returned { result, contents: contents.to_vec() }),
            Arrived::Woken(_) => Err(state("行の中のオブジェクトの戻りを待つ続きに、待ちの解けた知らせが届いた")),
        }
    }
}
