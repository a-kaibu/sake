//! 音の終端の関数が外へ頼むこと (区画の確保と後片付け、ゲストのヒープ、知らせと流れの終わり) と、借りるもの。

use kome::SignalOp;
use sake::end::End;
use sake::guest::Va;
use sake::host::{Output, Sound, SoundStream};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_winmm_core::wasapi::calls::{Block, Endpoints, Gone, Wanting};

use super::{finish, interface_of, second_interface_of};
use crate::views::sounding;
use crate::{Winmm, needs};

/// 音の終端の関数の借りるもの。
pub(super) fn endpoints<'a>(ctx: &'a mut Ctx<'_, '_, Winmm>) -> Endpoints<'a> {
    let now = ctx.now();
    let (guest, winmm, speakers) = sounding(ctx);
    Endpoints { guest, audio: &mut winmm.audio, speakers, now }
}

/// 参照の無くなった物を片付ける: 知らせのスレッドを起こし、流れを終え、区画を空ける。
fn dispose(ctx: &mut Ctx<'_, '_, Winmm>, Gone { wake, stream, second, main }: Gone) -> Result<(), End> {
    if let Some(wake) = wake {
        let process = ctx.process();
        ctx.env().kernel.signal(process, wake, SignalOp::Set(1))?;
    }
    let mut lent = None;
    if let Some((client, mut stream)) = stream {
        finish(&mut stream, ctx.env(), client);
        lent = Some(Va::new(stream.base));
    }
    if let Some(second) = second {
        ctx.free_com_object(second)?;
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
            Wanting::MakeSecond(thing) => ctx.com_object(second_interface_of(thing))?,
            Wanting::Block { bytes, of } => needs::task_block(ctx, name(of), &bytes)?,
            Wanting::Wake(wake) => {
                let process = ctx.process();
                ctx.env().kernel.signal(process, wake, SignalOp::Set(1))?;
                0
            }
            Wanting::Play { client, at, bytes } => {
                ctx.env().outputs.push(Output::Sound(Sound::Play { stream: SoundStream(client), at, bytes }));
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

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(sake::win::state("音の終端の頼みは待たない"))
    }
}
