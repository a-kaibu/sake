//! 開いた装置を閉じ、止め、再び鳴らし、繰り返しを抜ける waveOut の関数 (guest/audio.golden・guest/waveloop.golden)。

use kome::Instant;
use sake_core::end::Broken;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{Handle, WaveOut};
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt, Step};

use super::effects::{Asked, Effect, Notice, WOM_CLOSE, WOM_DONE, advance, callback, deliver};
use super::open::Notify;
use super::opened::Wave;
use super::queue::{Device, Settled};
use crate::volume::Loudness;

/// MMSYSERR_NOERROR。
pub(super) const NOERROR: u32 = 0;
/// MMSYSERR_INVALHANDLE。
pub(super) const INVALHANDLE: u32 = 5;
/// WAVERR_STILLPLAYING。
pub(super) const STILLPLAYING: u32 = 33;

/// 開いた装置の関数の借りる状態。
pub struct Playing<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// HWAVEOUT から装置へ。
    pub waves: &'a mut BTreeMap<u32, Wave>,
    /// プロセスの音の大きさ。
    pub loudness: &'a mut Loudness,
    /// 今の時刻。
    pub now: Instant,
}

/// 起こすことの後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Waiting {
    /// この値を返す。
    Answer(u32),
    /// 閉じた通知の手続きがあれば呼んでから MMSYSERR_NOERROR。
    Closed {
        /// 通知の仕方。
        notify: Notify,
        /// HWAVEOUT。
        handle: u32,
    },
}

/// 開いている (閉じていない) 装置。
pub(super) fn opened(waves: &mut BTreeMap<u32, Wave>, handle: WaveOut) -> Option<&mut Wave> {
    waves.get_mut(&handle.0).filter(|wave| !wave.closed)
}

/// `value` を返す一手。起こすことがあれば、先に頼む。
pub(super) fn answer(effects: Vec<Effect>, value: u32) -> Step<Asked, Waiting> {
    if effects.is_empty() { Step::Done(Answer::new(value)) } else { Step::Ask(Asked::Effects(effects), Waiting::Answer(value)) }
}

/// 起こすことが済んだ後の一手。
///
/// # 契約
/// - 後: 値を返すか、閉じた通知の手続きを呼んでから MMSYSERR_NOERROR @test(prop_closing_calls_the_function_after_the_effects)
pub(super) fn resumed(next: Waiting) -> Step<Asked, Waiting> {
    match next {
        Waiting::Answer(value) => Step::Done(Answer::new(value)),
        Waiting::Closed { notify, handle } => match callback(notify, Notice { message: WOM_CLOSE, handle, param: 0 }) {
            Some(invoke) => Step::Ask(Asked::Call(invoke), Waiting::Answer(NOERROR)),
            None => Step::Done(Answer::new(NOERROR)),
        },
    }
}

/// 一時停止・再開・リセット・繰り返しを抜ける関数の共通の形。
fn control(state: Playing<'_>, handle: WaveOut, change: fn(&mut Device, Settled) -> Vec<u32>) -> Result<Step<Asked, Waiting>, Halt> {
    let Playing { mut guest, waves, now, .. } = state;
    let Some(wave) = opened(waves, handle) else { return Ok(Step::Done(Answer::new(INVALHANDLE))) };
    let (settled, mut effects) = advance(wave, &mut guest, Handle(handle.0), now)?;
    for header in change(&mut wave.device, settled) {
        super::headers::mark_returned(&mut guest, header)?;
        if let Notify::Function { .. } = wave.notify {
            wave.calls.push_back((WOM_DONE, header));
        } else {
            effects.extend(deliver(wave.notify, Notice { message: WOM_DONE, handle: handle.0, param: header }));
        }
    }
    effects.push(Effect::Wake(wave.wake));
    Ok(answer(effects, NOERROR))
}

/// 続きが頼みの答えに合わない内部の障害。
pub(super) const MISSING: Halt = Halt::Broken(Broken::State("装置が無い"));

/// [`Playing`] を借りて起こすことを頼む waveOut の関数。始めだけが関数ごとに違う。
macro_rules! playing {
    ($(#[$doc:meta])* $name:ident, $args:ty, $start:expr) => {
        $(#[$doc])*
        pub struct $name;

        impl sake_winapi::step::Operation for $name {
            type Args = $args;
            type State<'a> = $crate::wave::control::Playing<'a>;
            type Ask = $crate::wave::effects::Asked;
            type Next = $crate::wave::control::Waiting;

            fn start(state: Self::State<'_>, args: Self::Args) -> Result<sake_winapi::step::Step<Self::Ask, Self::Next>, sake_winapi::step::Halt> {
                $start(state, args)
            }

            fn resume(_: Self::State<'_>, next: Self::Next, (): ()) -> Result<sake_winapi::step::Step<Self::Ask, Self::Next>, sake_winapi::step::Halt> {
                Ok($crate::wave::control::resumed(next))
            }
        }
    };
}
pub(super) use playing;

playing!(
    /// `waveOutPause(hwo)`。
    ///
    /// # 契約
    /// - 拒む: 無い装置は MMSYSERR_INVALHANDLE @test(prop_functions_refuse_an_unopened_device)
    /// - 後: 今の位置で一時停止して MMSYSERR_NOERROR @test(prop_control_functions_answer_and_wake)
    Pause,
    (WaveOut,),
    |state, (handle,): (WaveOut,)| control(state, handle, |device, settled| {
        device.pause(settled);
        Vec::new()
    })
);

playing!(
    /// `waveOutRestart(hwo)`。
    ///
    /// # 契約
    /// - 拒む: 無い装置は MMSYSERR_INVALHANDLE @test(prop_functions_refuse_an_unopened_device)
    /// - 後: 一時停止を解いて MMSYSERR_NOERROR @test(prop_control_functions_answer_and_wake)
    Restart,
    (WaveOut,),
    |state, (handle,): (WaveOut,)| control(state, handle, |device, settled| {
        device.restart(settled.at());
        Vec::new()
    })
);

playing!(
    /// `waveOutReset(hwo)`。
    ///
    /// # 契約
    /// - 拒む: 無い装置は MMSYSERR_INVALHANDLE @test(prop_functions_refuse_an_unopened_device)
    /// - 後: 列の全てのバッファを返して位置を 0 にし、MMSYSERR_NOERROR @test(prop_reset_returns_every_queued_buffer)
    Reset,
    (WaveOut,),
    |state, (handle,): (WaveOut,)| control(state, handle, |device, _| device.reset())
);

playing!(
    /// `waveOutBreakLoop(hwo)`。
    ///
    /// # 契約
    /// - 拒む: 無い装置は MMSYSERR_INVALHANDLE @test(prop_functions_refuse_an_unopened_device)
    /// - 後: 今の繰り返しを抜けて MMSYSERR_NOERROR (guest/waveloop.golden) @test(prop_control_functions_answer_and_wake)
    BreakLoop,
    (WaveOut,),
    |state, (handle,): (WaveOut,)| control(state, handle, |device, settled| {
        device.break_loop(settled);
        Vec::new()
    })
);

playing!(
    /// `waveOutClose(hwo)`。
    ///
    /// # 契約
    /// - 拒む: 無い装置は MMSYSERR_INVALHANDLE、列にバッファが残れば WAVERR_STILLPLAYING @test(prop_functions_refuse_an_unopened_device)
    /// - 後: 閉じた印を付けてホストへ知らせ、通知のスレッドを起こして WOM_CLOSE を届ける @test(prop_closing_calls_the_function_after_the_effects)
    Close,
    (WaveOut,),
    close
);

/// [`Close`] の始め。
fn close(state: Playing<'_>, (handle,): (WaveOut,)) -> Result<Step<Asked, Waiting>, Halt> {
    let Playing { mut guest, waves, loudness, now } = state;
    let Some(wave) = opened(waves, handle) else { return Ok(Step::Done(Answer::new(INVALHANDLE))) };
    let (_, mut effects) = advance(wave, &mut guest, Handle(handle.0), now)?;
    if wave.device.busy() {
        return Ok(answer(effects, STILLPLAYING));
    }
    wave.closed = true;
    let (notify, wake) = (wave.notify, wave.wake);
    if !waves.values().any(|wave| !wave.closed) {
        loudness.all_closed();
    }
    effects.push(Effect::Close { stream: handle.0 });
    effects.push(Effect::Wake(wake));
    let next = match notify {
        Notify::Function { .. } => Waiting::Closed { notify, handle: handle.0 },
        Notify::Nothing | Notify::Event(_) | Notify::Window(_) | Notify::Thread(_) => {
            effects.extend(deliver(notify, Notice { message: WOM_CLOSE, handle: handle.0, param: 0 }));
            Waiting::Answer(NOERROR)
        }
    };
    Ok(Step::Ask(Asked::Effects(effects), next))
}
