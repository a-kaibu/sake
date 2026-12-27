//! winmm の waveOut の関数の表と処理、通知のスレッドの一回分の処理 ([`service`])。

mod playback;
use self::playback::{wave_out_close, wave_out_pause, wave_out_restart, wave_out_reset, wave_out_get_position, wave_out_break_loop};
mod notices;
mod open;
use self::notices::{announce, deliver, settle, mark_done, wake};
pub(super) use self::notices::{serve};
mod headers;
use self::headers::{wave_out_prepare_header, wave_out_unprepare_header, wave_out_write};
use sake_winmm_core::wave::open::WaveOutOpen;
use sake::win::abi::{self, Guest};
use kome::ProcessId;

use super::Winmm;
use sake::end::End;
use sake::guest::Va;
use sake::run::Speakers;
use sake::win::api::{Api, Widths, api};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::{Env, Reply};

/// 実装している winmm の関数。
pub static APIS: [Api; 12] = [
    api!(Winmm, "waveInGetNumDevs", wave_in_get_num_devs, loads WaveDevices),
    api!(Winmm, "waveOutGetNumDevs", wave_out_get_num_devs, loads WaveDevices),
    Api { widths: Widths::Narrow, classes: Vec::new, ..api!(Winmm, "waveOutOpen", step(open::devices) WaveOutOpen, loads Unmeasured) },
    api!(Winmm, "waveOutClose", wave_out_close),
    api!(Winmm, "waveOutPrepareHeader", wave_out_prepare_header),
    api!(Winmm, "waveOutUnprepareHeader", wave_out_unprepare_header),
    api!(Winmm, "waveOutWrite", wave_out_write),
    api!(Winmm, "waveOutPause", wave_out_pause),
    api!(Winmm, "waveOutRestart", wave_out_restart),
    api!(Winmm, "waveOutReset", wave_out_reset),
    api!(Winmm, "waveOutBreakLoop", wave_out_break_loop),
    api!(Winmm, "waveOutGetPosition", wave_out_get_position),
];

/// MMSYSERR_* と WAVERR_*。
const MMSYSERR_NOERROR: u32 = 0;
const MMSYSERR_INVALHANDLE: u32 = 5;
const WAVERR_BADFORMAT: u32 = 32;
const WAVERR_STILLPLAYING: u32 = 33;
const WAVERR_UNPREPARED: u32 = 34;
/// WAVEHDR の dwFlags。
/// WAVEHDR の大きさと、dwFlags の位置。
const WAVEHDR_LEN: u32 = 32;
const FLAGS_AT: u32 = 16;
/// MMTIME の大きさと単位。
const MMTIME_LEN: u32 = 12;
/// 通知のメッセージ (MM_WOM_* と WOM_* は同じ番号)。
const WOM_OPEN: u32 = 0x3BB;
const WOM_CLOSE: u32 = 0x3BC;
const WOM_DONE: u32 = 0x3BD;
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

/// 装置の数を尋ねた後の最後のエラー: 装置をまだ数えても開いてもいないプロセスなら 0、他は変えない (guest/oncewavein.golden・
/// guest/netmisc.golden の wavein)。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 初めの問い合わせなら最後のエラーが 0 @test(sake::guests oncewavein::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>) -> Result<(), End>)]
fn counted(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<(), End> {
    if ctx.dll_mut().count() { ctx.set_last_error(WinError::SUCCESS) } else { Ok(()) }
}

/// # 契約
/// - 拒む: [`counted`] の拒むもの
/// - 後: sake の機械に録音の装置は無いので 0。最後のエラーは [`counted`] @test(sake::guests oncewavein::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, ()) -> Result<Reply, End>)]
fn wave_in_get_num_devs(ctx: &mut Ctx<'_, '_, Winmm>, (): ()) -> Result<Reply, End> {
    counted(ctx)?;
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: [`counted`] の拒むもの
/// - 後: 仮想の音の装置があれば 1、無ければ 0。最後のエラーは [`counted`] @test(sake::guests oncewavein::the_default_host_matches_windows)
fn wave_out_get_num_devs(ctx: &mut Ctx<'_, '_, Winmm>, (): ()) -> Result<Reply, End> {
    counted(ctx)?;
    Ok(Reply::Return(match ctx.core().speakers {
        Speakers::Virtual => 1,
        Speakers::None => 0,
    }))
}

/// 開いている装置。無ければ MMSYSERR_INVALHANDLE を返す。
fn wave_of(winmm: &Winmm, handle: u32) -> Result<(), Reply> {
    match winmm.waves.get(&handle) {
        Some(wave) if !wave.closed => Ok(()),
        Some(_) | None => Err(Reply::Return(MMSYSERR_INVALHANDLE)),
    }
}
