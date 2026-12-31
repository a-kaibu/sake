//! 声に付ける効果の列の記述を読み、効果の周波数を決める。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::step::{Guest, halted};
use sake_xaudio2_core::building::{Listed, Reading, listed as read_chain};

use super::super::state::Xaudio2;

/// `chain` の XAUDIO2_EFFECT_CHAIN を読む。空の列は `None`。出力のチャンネルの数は `channels` でなければならない。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, &str, Va, u16) -> Result<Result<Option<Listed>, Reply>, End>)]
pub(crate) fn listed(ctx: &mut Ctx<'_, '_, Xaudio2>, api: &'static str, chain: Va, channels: u16) -> Result<Result<Option<Listed>, Reply>, End> {
    let (process, at) = (ctx.process(), ctx.at());
    let (audio, _, env) = ctx.parts();
    match read_chain(Guest::new(env, process), &audio.meters, chain, channels) {
        Ok(Reading::Empty) => Ok(Ok(None)),
        Ok(Reading::Refused) => Ok(Err(Reply::Return(super::super::REFUSED))),
        Ok(Reading::Chain(read)) => Ok(Ok(Some(read))),
        Err(halt) => halted(api, at, halt).map(Err),
    }
}
