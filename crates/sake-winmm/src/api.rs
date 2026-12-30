//! winmm の waveOut の関数の表と処理、通知のスレッドの一回分の処理 ([`service`])。

mod notices;
mod open;
use self::notices::announce;
pub(super) use self::notices::serve;
use sake_winmm_core::wave::control::{BreakLoop, Close, Pause, Playing, Reset, Restart};
use sake_winmm_core::wave::headers::{UnprepareHeader, Write, wave_out_prepare_header};
use sake_winmm_core::wave::open::WaveOutOpen;
use sake_winmm_core::wave::position::GetPosition;
use sake::win::abi::{self, Guest};
use kome::ProcessId;

use super::Winmm;
use super::views::sounding;
use sake_winmm_core::devices::{Counting, wave_in_get_num_devs, wave_out_get_num_devs};
use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, Widths, api};
use sake::win::ctx::Ctx;
use sake::win::Env;

/// 実装している winmm の関数。
pub static APIS: [Api; 12] = [
    api!(Winmm, "waveInGetNumDevs", narrow pure(counting) wave_in_get_num_devs, loads WaveDevices),
    api!(Winmm, "waveOutGetNumDevs", narrow pure(counting) wave_out_get_num_devs, loads WaveDevices),
    Api { widths: Widths::Narrow, classes: Vec::new, ..api!(Winmm, "waveOutOpen", step(open::devices) WaveOutOpen, loads Unmeasured) },
    api!(Winmm, "waveOutClose", narrow step(playing) Close),
    api!(Winmm, "waveOutPrepareHeader", narrow pure(playing) wave_out_prepare_header),
    api!(Winmm, "waveOutUnprepareHeader", narrow step(playing) UnprepareHeader),
    api!(Winmm, "waveOutWrite", narrow step(playing) Write),
    api!(Winmm, "waveOutPause", narrow step(playing) Pause),
    api!(Winmm, "waveOutRestart", narrow step(playing) Restart),
    api!(Winmm, "waveOutReset", narrow step(playing) Reset),
    api!(Winmm, "waveOutBreakLoop", narrow step(playing) BreakLoop),
    api!(Winmm, "waveOutGetPosition", narrow step(playing) GetPosition),
];

/// MMSYSERR_NOERROR と WAVERR_BADFORMAT。
const MMSYSERR_NOERROR: u32 = 0;
const WAVERR_BADFORMAT: u32 = 32;
/// 装置を開いた通知 (MM_WOM_OPEN と WOM_OPEN は同じ番号)。
const WOM_OPEN: u32 = 0x3BB;
/// 通知のスレッドの一回の処理で、待ちが直ちに解けてやり直す回数の上限。
pub(super) const RETRIES: u32 = 4;

/// ゲストの 32 ビットの語を読む。読めなければ `None`。
#[flux_rs::spec(fn(ProcessId, &mut Env, u32) -> Result<Option<[u32; N]>, End>)]
pub(super) fn read_words<const N: usize>(process: ProcessId, env: &mut Env<'_>, addr: u32) -> Result<Option<[u32; N]>, End> {
    let Ok(bytes) = abi::read_vec(process, env, Va::new(addr), size_of::<[u32; N]>()).or_fault()? else {
        return Ok(None);
    };
    let mut words = [0u32; N];
    for (word, chunk) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*chunk);
    }
    Ok(Some(words))
}

/// ゲストへ 32 ビットの語を書く。書けなければ `false`。
#[flux_rs::spec(fn(ProcessId, &mut Env, u32, u32) -> Result<bool, End>)]
pub(super) fn write_word(process: ProcessId, env: &mut Env<'_>, addr: u32, value: u32) -> Result<bool, End> {
    Ok(abi::write_u32(process, env, Va::new(addr), value).or_fault()?.is_ok())
}

/// 装置の数の関数の借りる状態。
fn counting<'a>(ctx: &'a mut Ctx<'_, '_, Winmm>) -> Counting<'a> {
    let (_, winmm, speakers) = sounding(ctx);
    Counting { counted: &mut winmm.counted, next: winmm.next, speakers }
}

/// 開いた装置の関数の借りる状態。
fn playing<'a>(ctx: &'a mut Ctx<'_, '_, Winmm>) -> Playing<'a> {
    let process = ctx.process();
    let (winmm, _, env) = ctx.parts();
    let now = env.kernel.now();
    Playing { guest: sake::win::step::Guest::new(env, process), waves: &mut winmm.waves, loudness: &mut winmm.loudness, now }
}
