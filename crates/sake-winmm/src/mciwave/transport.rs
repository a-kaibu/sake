//! 開いた装置の再生・停止・移動・状態の答え。装置の進み方は [`sake_winmm_core::wave::transport`]。

use kome::{Instant, SignalOp};
use sake::end::End;
use sake::host::Output;
use sake::win::ctx::Ctx;
use sake_winmm_core::effect::{Effect, Effects};
use sake_winmm_core::wave::transport::Playing;

use super::super::Winmm;
use super::super::mcimovie::{self, MM_MCINOTIFY};
use super::super::needs;
use super::*;

/// 装置の操作の後にすることを順にする。
///
/// # 契約
/// - 拒む: 印を立てられないか、知らせを積めないか、スレッドを起こせなければ `End`
/// - 後: 音の知らせ、待つ印、ウィンドウへの知らせ、スレッドの目覚ましを並びの順にする @test(sake::guests mciwave::the_default_host_matches_windows)
pub(in super::super) fn apply(ctx: &mut Ctx<'_, '_, Winmm>, Effects(effects): Effects) -> Result<(), End> {
    for effect in effects {
        match effect {
            Effect::Sound(sound) => ctx.env().outputs.push(Output::Sound(sound)),
            Effect::Ended(ended) => {
                let process = ctx.process();
                ctx.env().kernel.signal(process, ended, SignalOp::Set(1))?;
            }
            Effect::Notify { target, notice, id } => needs::post_to_window(ctx, target, MM_MCINOTIFY, notice.word(), id)?,
            Effect::Picture { screen, picture } => needs::show_picture(ctx, screen, &picture)?,
            Effect::Wake => mcimovie::wake(ctx)?,
            Effect::Release(ended) => {
                let process = ctx.process();
                ctx.env().kernel.release_object(process, ended)?;
            }
        }
    }
    Ok(())
}

/// 番号 `id` の装置に `act` をして、後にすることをする。
///
/// # 契約
/// - 拒む: 装置が無ければ `End`、[`apply`] の拒むもの
/// - 後: `act` の答え @test(sake::guests mciwave::the_default_host_matches_windows)
pub(super) fn operate<T>(ctx: &mut Ctx<'_, '_, Winmm>, id: u32, act: impl FnOnce(Playing<'_>, Instant, &mut Effects) -> T) -> Result<T, End> {
    let now = ctx.now();
    let mut effects = Effects::default();
    let answer = act(Playing { id, deck: deck(ctx, id)? }, now, &mut effects);
    apply(ctx, effects)?;
    Ok(answer)
}
