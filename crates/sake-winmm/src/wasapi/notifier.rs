//! 音量の変化を通知の相手へ届けるスレッド。
//!
//! 知らせの並びと中身は [`sake_winmm_core::wasapi::calls::listeners`]。

use kome::Deadline;
use sake::end::End;
use sake::win::Reply;
use sake::win::callback::{Arg, Callback, Then};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::ended;
use sake_winapi::invoke::Argument;
use sake_winmm_core::wasapi::calls::listeners::delivery;

use super::super::Winmm;
use crate::needs;
use crate::views::sounding;

/// 眠れずに回り続ける回数の限り。
const RETRIES: u32 = 64;

/// 通知のスレッドの一回分: 並んでいる知らせを一つ相手へ届けるか、次の知らせまで眠る。スレッドはプロセスが終わるまで生きる。
///
/// # 契約
/// - 拒む: 通知のスレッドが無い、相手の仮想関数の表が読めない、眠れずに回り続ければ `End`
/// - 後: 呼び出しか、眠る答え @test(sake::guests wasapinotify::the_default_host_matches_windows)
pub(crate) fn serve(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Reply, End> {
    let thread = ctx.thread();
    for _ in 0..RETRIES {
        let speaker = &mut ctx.dll_mut().audio.speaker;
        let notifier = speaker.notifier.ok_or(state("通知のスレッドが無い"))?;
        let due = speaker.pending.front().map(|notice| notice.due);
        let now = ctx.now();
        if due.is_some_and(|due| due <= now)
            && let Some(notice) = ctx.dll_mut().audio.speaker.pending.pop_front()
        {
            let (mut guest, _, _) = sounding(ctx);
            let invoke = delivery(&mut guest, notice).map_err(|halt| ended("IAudioEndpointVolumeCallback::OnNotify", halt))?;
            let args = invoke.args.into_iter().map(|argument| match argument {
                Argument::Value(value) => Ok(Arg::Value(value)),
                Argument::Block(bytes) => Ok(Arg::Record(bytes)),
                Argument::LongPtr(_) | Argument::Double(_) => Err(state("通知の引数は語と中身だけ")),
            }).collect::<Result<Vec<_>, _>>()?;
            return Ok(Reply::Call(Callback { target: invoke.target, args: args.into(), then: Then::Service }));
        }
        let (_, _, env) = ctx.parts();
        let deadline = match due {
            Some(due) => Deadline::At(due),
            None => Deadline::Never,
        };
        if let Some(blocked) = needs::sleep(env, thread, notifier.wake, deadline)? {
            return Ok(blocked);
        }
    }
    Err(state("通知のスレッドの待ちが何も無いのに解け続けた"))
}
