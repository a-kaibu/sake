//! WAVEHDR を読み、準備し、装置の列へ足す waveOut の関数。

use sake_winapi::args::{DataLength, Handle, WaveOut};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WaveHeaderAt;
use sake_winapi::word::Word;
use sake_winapi::step::{Answer, Halt, Step, refuse_fault};

use super::cases::WaveCase;
use super::control::{INVALHANDLE, MISSING, NOERROR, Playing, STILLPLAYING, Waiting, answer, opened, playing};
use super::effects::{Asked, Effect, advance};
use super::header::{self, Turn};
use super::layout::{Header, layout};
use super::queue::{Buffer, Looping};

/// WAVERR_UNPREPARED。
const UNPREPARED: u32 = 34;
/// 大きさ `size` の WAVEHDR を読む。
fn read(guest: &mut Guest<'_>, header: WaveHeaderAt, size: DataLength) -> Result<Header, Halt> {
    let layout = layout(header.width());
    if size.0 < layout.size {
        return Err(Halt::Refused(WaveCase::WaveHeaderTooSmall.into()));
    }
    let bytes = refuse_fault(guest.short_vec(header.at(), sake_num::host_len(layout.loops.saturating_add(4))), WaveCase::UnreadableWaveHeader)?;
    Ok(layout.header(&bytes))
}

/// WAVEHDR の dwFlags を `flags` にする。
fn set_flags(guest: &mut Guest<'_>, header: WaveHeaderAt, flags: u32) -> Result<(), Halt> {
    refuse_fault(guest.write_words(header.at().wrapping_add(layout(header.width()).flags), &[flags]), WaveCase::UnwritableWaveHeader)
}

/// 返ったバッファの dwFlags: WHDR_DONE を立て、WHDR_INQUEUE を下ろす。
pub(super) fn mark_returned(guest: &mut Guest<'_>, header: u32, word: Word) -> Result<(), Halt> {
    let at = Va::new(header).wrapping_add(layout(word).flags);
    let [flags] = refuse_fault(guest.words::<1>(at), WaveCase::WaveHeaderUnreadableBeforeReturn)?;
    refuse_fault(guest.write_words(at, &[Turn::Returned.flags(flags)]), WaveCase::WaveHeaderUnreadableBeforeReturn)
}

/// `waveOutPrepareHeader(hwo, pwh, cbwh)`。
///
/// # 契約
/// - 拒む: 無い装置は MMSYSERR_INVALHANDLE、小さい・読めない・書けない WAVEHDR は扱わない @test(prop_functions_refuse_an_unopened_device)
/// - 後: WHDR_PREPARED を立てて MMSYSERR_NOERROR @test(prop_preparing_and_unpreparing_flip_the_prepared_flag)
///
/// # Errors
///
/// 読めないか書けない WAVEHDR。
pub fn wave_out_prepare_header(state: Playing<'_>, (handle, at, size): (WaveOut, WaveHeaderAt, DataLength)) -> Result<Answer, Halt> {
    let Playing { mut guest, waves, .. } = state;
    if opened(waves, handle).is_none() {
        return Ok(Answer::new(INVALHANDLE));
    }
    let header = read(&mut guest, at, size)?;
    set_flags(&mut guest, at, header.flags | header::PREPARED)?;
    Ok(Answer::new(NOERROR))
}

playing!(
    /// `waveOutUnprepareHeader(hwo, pwh, cbwh)`。
    ///
    /// # 契約
    /// - 拒む: 無い装置は MMSYSERR_INVALHANDLE、列にあれば WAVERR_STILLPLAYING @test(prop_functions_refuse_an_unopened_device)
    /// - 後: WHDR_PREPARED を下ろして MMSYSERR_NOERROR @test(prop_preparing_and_unpreparing_flip_the_prepared_flag)
    UnprepareHeader,
    (WaveOut, WaveHeaderAt, DataLength),
    unprepare
);

/// [`UnprepareHeader`] の始め。
fn unprepare(state: Playing<'_>, (handle, at, size): (WaveOut, WaveHeaderAt, DataLength)) -> Result<Step<Asked, Waiting>, Halt> {
    let Playing { mut guest, waves, now, .. } = state;
    let Some(wave) = opened(waves, handle) else { return Ok(Step::Done(Answer::new(INVALHANDLE))) };
    let (_, effects) = advance(wave, &mut guest, Handle(handle.0), now)?;
    let header = read(&mut guest, at, size)?;
    if wave.device.queued(at.at().get()) {
        return Ok(answer(effects, STILLPLAYING));
    }
    set_flags(&mut guest, at, Turn::Unprepared.flags(header.flags))?;
    Ok(answer(effects, NOERROR))
}

playing!(
    /// `waveOutWrite(hwo, pwh, cbwh)`。
    ///
    /// # 契約
    /// - 拒む: 無い装置は MMSYSERR_INVALHANDLE、準備していなければ WAVERR_UNPREPARED。列にあるバッファとフレームの倍数でない長さは扱わない @test(prop_functions_refuse_an_unopened_device)
    /// - 後: WHDR_INQUEUE を立てて装置の列の終わりへ足し、通知のスレッドを起こして MMSYSERR_NOERROR @test(prop_writing_queues_prepared_buffers)
    Write,
    (WaveOut, WaveHeaderAt, DataLength),
    write
);

/// [`Write`] の始め。
fn write(state: Playing<'_>, (handle, at, size): (WaveOut, WaveHeaderAt, DataLength)) -> Result<Step<Asked, Waiting>, Halt> {
    let Playing { mut guest, waves, now, .. } = state;
    if opened(waves, handle).is_none() {
        return Ok(Step::Done(Answer::new(INVALHANDLE)));
    }
    let header = read(&mut guest, at, size)?;
    if header.flags & header::PREPARED == 0 {
        return Ok(Step::Done(Answer::new(UNPREPARED)));
    }
    let wave = opened(waves, handle).ok_or(MISSING)?;
    let (settled, mut effects) = advance(wave, &mut guest, Handle(handle.0), now)?;
    if wave.device.queued(at.at().get()) {
        return Err(Halt::Refused(WaveCase::ResendQueuedBuffer.into()));
    }
    let block = u32::from(wave.device.pcm().block());
    if !header.len.is_multiple_of(block) {
        return Err(Halt::Refused(WaveCase::LengthNotFrameMultiple.into()));
    }
    set_flags(&mut guest, at, Turn::Queued.flags(header.flags))?;
    let looping = Looping { begin: header.flags & header::BEGIN_LOOP != 0, end: header.flags & header::END_LOOP != 0, count: header.loops };
    wave.device.write(Buffer { header: at.at().get(), data: header.data, len: header.len, looping }, settled);
    effects.push(Effect::Wake(wave.wake));
    Ok(answer(effects, NOERROR))
}
