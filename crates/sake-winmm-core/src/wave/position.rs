//! `waveOutGetPosition`: 装置を今まで進めて、位置を MMTIME に書く。

use sake_winapi::args::{DataLength, Handle, WaveOut};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Step, refuse_fault};

use super::cases::WaveCase;
use super::control::{INVALHANDLE, NOERROR, Playing, Waiting, answer, opened, playing};
use super::effects::{Asked, advance};
use super::header::{Position, Reading};

/// MMTIME の大きさ。
const MMTIME_LEN: u32 = 12;

playing!(
    /// `waveOutGetPosition(hwo, pmmt, cbmmt)`。
    ///
    /// # 契約
    /// - 拒む: 無い装置は MMSYSERR_INVALHANDLE、小さい・読めない・書けない MMTIME と測っていない単位は扱わない @test(prop_functions_refuse_an_unopened_device)
    /// - 後: 今の位置をバイト (TIME_MS も Windows と同じくバイト) かサンプルで、下の 32 ビットを書いて MMSYSERR_NOERROR @test(prop_the_position_is_what_the_device_played)
    GetPosition,
    (WaveOut, Va, DataLength),
    get_position
);

/// [`GetPosition`] の始め。
fn get_position(state: Playing<'_>, (handle, time, size): (WaveOut, Va, DataLength)) -> Result<Step<Asked, Waiting>, Halt> {
    let Playing { mut guest, waves, now, .. } = state;
    let Some(wave) = opened(waves, handle) else { return Ok(Step::Done(Answer::new(INVALHANDLE))) };
    if size.0 < MMTIME_LEN {
        return Err(Halt::Refused(WaveCase::MmTimeTooSmall.into()));
    }
    let [kind] = refuse_fault(guest.words::<1>(time), WaveCase::UnreadableMmTime)?;
    let (settled, effects) = advance(wave, &mut guest, Handle(handle.0), now)?;
    let bytes = wave.device.position(settled.at());
    let position = Position { bytes, block: u32::from(wave.device.pcm().block()) };
    let Reading { kind, value } = position.read(kind).ok_or(Halt::Refused(WaveCase::OtherTimeUnit.into()))?;
    refuse_fault(guest.write_words(time, &[kind]), WaveCase::UnwritableMmTime)?;
    refuse_fault(guest.write_words(time.wrapping_add(4), &[value]), WaveCase::UnwritableMmTime)?;
    Ok(answer(effects, NOERROR))
}
