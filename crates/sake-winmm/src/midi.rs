//! midiOut の頼みを済ます殻。確かめと状態は `sake_winmm_core::midi`。

use core::fmt::Debug;

use sake::end::End;
use sake::host::{Output, Sound, SoundStream};
use sake::run::Speakers;
use sake::win::api::{Api, api};
use sake::win::callback::Callback;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::{Env, Reply};
use sake_save::Save;
use sake_winmm_core::midi::calls::{Close, Midi, Open, Reset, ShortMsg, Told, Wanting};
use sake_winmm_core::midi::query::{GetDevCapsA, GetDevCapsW, GetId, GetNumDevs, GetVolume, Message, SetVolume};
use sake_winmm_core::midi::headers::{LongMsg, PrepareHeader, UnprepareHeader};
use sake_winmm_core::midi::{Notify, Ports};
use sake_winmm_core::wave::effects::{Notice, deliver};

use super::{Winmm, api as wave_api, needs};

/// 実装している winmm の関数。
pub static APIS: [Api; 14] = [
    api!(Winmm, "midiOutGetNumDevs", narrow step(midi) GetNumDevs),
    api!(Winmm, "midiOutGetDevCapsA", narrow step(midi) GetDevCapsA),
    api!(Winmm, "midiOutGetDevCapsW", narrow step(midi) GetDevCapsW),
    api!(Winmm, "midiOutOpen", narrow step(midi) Open),
    api!(Winmm, "midiOutClose", narrow step(midi) Close),
    api!(Winmm, "midiOutShortMsg", narrow step(midi) ShortMsg),
    api!(Winmm, "midiOutLongMsg", narrow step(midi) LongMsg),
    api!(Winmm, "midiOutPrepareHeader", narrow step(midi) PrepareHeader),
    api!(Winmm, "midiOutUnprepareHeader", narrow step(midi) UnprepareHeader),
    api!(Winmm, "midiOutReset", narrow step(midi) Reset),
    api!(Winmm, "midiOutGetVolume", narrow step(midi) GetVolume),
    api!(Winmm, "midiOutSetVolume", narrow step(midi) SetVolume),
    api!(Winmm, "midiOutGetID", narrow step(midi) GetId),
    api!(Winmm, "midiOutMessage", narrow step(midi) Message),
];

/// 処理が借りる状態。
fn midi<'a>(ctx: &'a mut Ctx<'_, '_, Winmm>) -> Midi<'a> {
    let sounds = matches!(ctx.core().speakers, Speakers::Virtual);
    let process = ctx.process();
    let (winmm, _, env) = ctx.parts();
    let now = env.kernel.now();
    Midi { guest: sake::win::step::Guest::new(env, process), ports: &mut winmm.midi, sounds, now }
}

/// プロセスの終わりに、開いた装置の音の流れを閉じる。
///
/// # 契約
/// - 後: 開いている装置が無くなる @test(sake::guests midiout::the_default_host_matches_windows)
pub(super) fn release(ports: &mut Ports, env: &mut Env<'_>) {
    if let Some(port) = ports.open.take() {
        env.outputs.push(Output::Sound(Sound::Close { stream: SoundStream(port.handle) }));
    }
}

/// 手続きでない通知を届ける。
fn post(ctx: &mut Ctx<'_, '_, Winmm>, notify: Notify, notice: Notice) -> Result<(), End> {
    match deliver(notify, notice) {
        Some(effect) => wave_api::perform(ctx, std::iter::once(effect).collect()),
        None => Ok(()),
    }
}

impl Carry<Winmm> for Wanting {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Winmm>, keep: Keep<N>) -> Result<Carried<Told, N>, End> {
        let told = match self {
            Wanting::Window(hwnd) => Told::Window(needs::window_exists(ctx, hwnd)),
            Wanting::Handle => Told::Handle(ctx.dll_mut().take_handle().ok_or(End::Limit(kome::Resource::Objects))?),
            Wanting::Deliver { sounds, notice } => {
                ctx.parts().2.outputs.extend(sounds.into_iter().map(Output::Sound));
                match notice {
                    Some((Notify::Function { proc_addr, instance }, Notice { message, handle, param })) => {
                        let args = wave_api::callback_args([handle, message, param], instance);
                        return Ok(Carried::Later(Reply::Call(Callback { target: proc_addr, args: args.into(), then: keep.then() })));
                    }
                    Some((notify, notice)) => post(ctx, notify, notice)?,
                    None => {}
                }
                Told::Done
            }
        };
        Ok(Carried::Now(told, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Told, End> {
        Ok(Told::Done)
    }
}
