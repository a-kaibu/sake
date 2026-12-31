//! 知らせのイベントを装置の周期ごとに立てるスレッド。
//!
//! 時刻の数え方は [`sake_winmm_core::wasapi::beat`]。

use kome::{Deadline, SignalOp};
use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::state;

use super::advance;
use crate::needs;
use crate::Winmm;

/// 知らせのスレッドが眠れずに回り続ける回数の限り。
const RETRIES: u32 = 64;

/// 知らせのスレッドの一回分: 境を過ぎていれば流れを進めてイベントを立て、次の境まで待つ。手放したクライアントのスレッドは終える。
///
/// # 契約
/// - 拒む: 知らせの無いスレッド、眠れずに回り続ければ `End`
/// - 後: 眠るか終わる答え @test(sake::guests wasapiflags::the_default_host_matches_windows)
pub(crate) fn serve(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Reply, End> {
    let thread = ctx.thread();
    for _ in 0..RETRIES {
        let (winmm, core, env) = ctx.parts();
        let now = env.kernel.now();
        let pacer = winmm.audio.pacers.get_mut(&thread).ok_or(state("知らせの無いスレッド"))?;
        let Some(client) = pacer.client else {
            let (event, wake) = (pacer.event, pacer.wake);
            winmm.audio.pacers.remove(&thread);
            env.kernel.release_object(core.process, event)?;
            env.kernel.release_object(core.process, wake)?;
            env.kernel.terminate_thread(thread, kome::ExitCode::new(0))?;
            return Ok(Reply::Ended);
        };
        if pacer.beat.due(now) {
            let event = pacer.event;
            if let Some(stream) = winmm.audio.streams.get_mut(&client) {
                advance(stream, env, client);
            }
            env.kernel.signal(core.process, event, SignalOp::Set(1))?;
            continue;
        }
        let deadline = match pacer.beat.next() {
            Some(at) => Deadline::At(at),
            None => Deadline::Never,
        };
        let wake = pacer.wake;
        if let Some(blocked) = needs::sleep(env, thread, wake, deadline)? {
            return Ok(blocked);
        }
    }
    Err(state("知らせのスレッドの待ちが何も無いのに解け続けた"))
}
