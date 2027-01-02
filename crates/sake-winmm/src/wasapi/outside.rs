//! 音の終端の関数が外へ頼むこと (区画の確保と後片付け、ゲストのヒープ、知らせと流れの終わり) と、借りるもの。

use kome::{ObjectId, SignalOp};
use sake::end::End;
use sake_num::{Absent, OrAbsent as _};
use sake::guest::Va;
use sake::host::{Output, Sound, SoundFormat, SoundSample, SoundStream};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_winapi::invoke::Invoke;
use sake_winmm_core::wasapi::audio::{Notifier, Pacer};
use sake_winmm_core::wasapi::beat::Beat;
use sake_winmm_core::wasapi::calls::events::Listening;
use sake_winmm_core::wasapi::calls::{Block, Endpoints, Gone, Wanting};

use super::{finish, interface_of, other_interface_of};
use crate::views::sounding;
use crate::needs::{self, Service};
use crate::Winmm;

/// 音の終端の関数の借りるもの。
pub(super) fn endpoints<'a>(ctx: &'a mut Ctx<'_, '_, Winmm>) -> Endpoints<'a> {
    let now = ctx.now();
    let (guest, winmm, speakers) = sounding(ctx);
    Endpoints { guest, audio: &mut winmm.audio, speakers, now }
}

/// SetEventHandle の借りるもの。
pub(super) fn listening<'a>(ctx: &'a mut Ctx<'_, '_, Winmm>) -> Listening<'a> {
    let (winmm, core, _) = ctx.parts();
    Listening { audio: &winmm.audio, handles: &core.handles }
}

/// クライアント `client` の知らせのスレッドを作り、イベント `event` を持つ。
fn pace(ctx: &mut Ctx<'_, '_, Winmm>, client: u32, event: ObjectId) -> Result<(), End> {
    let (_, core, env) = ctx.parts();
    env.kernel.retain_object(core.process, event)?;
    let (thread, wake) = needs::spawn_service(ctx, Service::Stream, client)?;
    ctx.dll_mut().audio.pacers.insert(thread, Pacer { client: Some(client), event, wake, beat: Beat::Still });
    Ok(())
}

/// 参照の無くなった物を片付ける: 知らせのスレッドを起こし、流れを終え、区画を空ける。
fn dispose(ctx: &mut Ctx<'_, '_, Winmm>, Gone { wake, stream, others, main }: Gone) -> Result<(), End> {
    if let Some(wake) = wake {
        let process = ctx.process();
        ctx.env().kernel.signal(process, wake, SignalOp::Set(1))?;
    }
    let mut lent = None;
    if let Some((client, mut stream)) = stream {
        finish(&mut stream, ctx.env(), client);
        lent = Some(Va::new(stream.base));
    }
    for other in others {
        ctx.free_com_object(other)?;
    }
    if let Some(base) = lent {
        ctx.free_pages(base)?;
    }
    ctx.free_com_object(main)
}

/// ブロックを作る関数の名前。
const fn name(of: Block) -> &'static str {
    match of {
        Block::Id => "IMMDevice::GetId",
        Block::Value => "IPropertyStore::GetValue",
        Block::Mix => "IAudioClient::GetMixFormat",
        Block::Closest => "IAudioClient::IsFormatSupported",
    }
}

impl Carry<Winmm> for Wanting {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Winmm>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let address = match self {
            Wanting::Make(thing) => ctx.com_object(interface_of(thing))?,
            Wanting::MakeFace { thing, face } => ctx.com_object(other_interface_of(thing, face))?,
            Wanting::Block { bytes, of } => needs::task_block(ctx, name(of), &bytes)?,
            Wanting::Pages(len) => needs::allocate_sound(ctx, len)?.map(Va::get).absent(Absent::Declined, 0),
            Wanting::Open { client, rate, channels } => {
                let format = SoundFormat { rate, channels, sample: SoundSample::Signed16 };
                ctx.env().outputs.push(Output::Sound(Sound::Open { stream: SoundStream(client), format }));
                0
            }
            Wanting::Pace { client, event } => {
                pace(ctx, client, event)?;
                0
            }
            Wanting::Wake(wake) => {
                let process = ctx.process();
                ctx.env().kernel.signal(process, wake, SignalOp::Set(1))?;
                0
            }
            Wanting::Play { client, at, bytes } => {
                ctx.env().outputs.push(Output::Sound(Sound::Play { stream: SoundStream(client), at, bytes }));
                0
            }
            Wanting::Call(invoke) => {
                return Ok(match <Invoke as Carry<Winmm>>::carry(invoke, ctx, keep)? {
                    Carried::Now(_, keep) => Carried::Now(0, keep),
                    Carried::Later(reply) => Carried::Later(reply),
                });
            }
            Wanting::Notifier => {
                let (thread, wake) = needs::spawn_service(ctx, Service::Volume, 0)?;
                ctx.dll_mut().audio.speaker.notifier = Some(Notifier { thread, wake });
                0
            }
            Wanting::Loudness([left, right]) => {
                ctx.env().outputs.push(Output::Sound(Sound::Loudness { left, right }));
                0
            }
            Wanting::Dispose(gone) => {
                for one in gone {
                    dispose(ctx, one)?;
                }
                0
            }
        };
        Ok(Carried::Now(address, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<u32, End> {
        // 待つのは通知の相手の AddRef と Release の呼び出しだけ。
        arrived.long().map(|_| 0)
    }
}
