//! 純粋な形の方法が借りる状態と、その頼みの果たし方。

use sake_dsound_core::buffer::Buffers;
use sake_dsound_core::buffer::playback::Playback;
use sake_save::Save;
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};

use super::super::{Dsound, notify, playback};

/// バッファの方法の借りる状態。
pub(crate) fn buffers<'a>(ctx: &'a mut Ctx<'_, '_, Dsound>) -> Buffers<'a> {
    let process = ctx.process();
    let (dsound, _, env) = ctx.parts();
    let now = env.kernel.now();
    Buffers { guest: Guest::new(env, process), objects: &mut dsound.objects, now, cursor_locked: &mut dsound.cursor_locked }
}

/// 出力を開くか閉じる。
#[derive(Clone, Copy)]
enum Output {
    Open,
    Close,
}

/// バッファ `target` の出力を開くか閉じ、開いているかを返す。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, u32, Output) -> Result<bool, End>)]
fn output(ctx: &mut Ctx<'_, '_, Dsound>, target: u32, output: Output) -> Result<bool, End> {
    let (buffer, env) = playback::lent(ctx, target)?;
    match output {
        Output::Open => playback::open(buffer, env, target)?,
        Output::Close => playback::close(buffer, env, target),
    }
    Ok(buffer.output.is_some())
}

/// 頼みを果たす。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, Playback) -> Result<(), End>)]
fn perform(ctx: &mut Ctx<'_, '_, Dsound>, asked: Playback) -> Result<(), End> {
    match asked {
        Playback::Advance(targets) => {
            let mut index = 0;
            while let Some(&target) = targets.get(index) {
                playback::advance(ctx, target)?;
                index = index.saturating_add(1);
            }
            Ok(())
        }
        Playback::Sync(target) => {
            playback::advance(ctx, target)?;
            notify::scan(ctx, target)
        }
        Playback::Started(target) => {
            let open = output(ctx, target, Output::Open)?;
            notify::scan(ctx, target)?;
            if open { notify::wake_service(ctx, target) } else { notify::poke_service(ctx, target) }
        }
        Playback::Stopped { target, was_playing } => {
            output(ctx, target, Output::Close)?;
            if was_playing {
                notify::scan_stop(ctx, target)?;
            }
            notify::poke_service(ctx, target)
        }
        Playback::Moved { target, from, to } => {
            notify::scan_seek(ctx, target, from, to)?;
            notify::poke_service(ctx, target)
        }
        Playback::Reopen(target) => {
            output(ctx, target, Output::Close)?;
            output(ctx, target, Output::Open)?;
            notify::poke_service(ctx, target)
        }
        Playback::Poke(target) => notify::poke_service(ctx, target),
    }
}

impl Carry<Dsound> for Playback {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dsound>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        perform(ctx, self)?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("音の出力と通知はその場で進める"))
    }
}
