//! waveInOpen と midiInOpen。何をどの順で確かめるか。録音の装置は無いので、確かめを通った呼び出しは MMSYSERR_BADDEVICEID。

use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::args::{DeviceNumber, Flags, Hwnd};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::SizeT;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};

use super::cases::RecordCase;
use super::{BADDEVICEID, INVALFLAG, INVALPARAM};
use crate::flags::{CallbackKind, callback_kind};
use crate::wave::open::WAVE_MAPPER;

/// WAVE_FORMAT_QUERY。
const QUERY: u32 = 0x0000_0001;
/// WAVE_MAPPED。
const MAPPED: u32 = 0x0000_0004;
/// waveInOpen と midiInOpen の受けない指定のビット (guest/recording.golden)。
const WAVE_UNACCEPTED: u32 = 0x0000_7E10;
const MIDI_UNACCEPTED: u32 = 0x0000_3FDA;

/// 処理が関数の外へ頼むこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// 窓があるかを調べる。
    Window(Hwnd),
}

impl Ask for Asked {
    type Reply = bool;
}

/// 窓を調べる間に持ち越す呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Request {
    out: Va,
    device: u32,
    /// waveInOpen の WAVEFORMATEX の番地。
    format: Va,
    flags: u32,
}

/// 通知先が窓なら、その窓。
fn window_of(flags: u32, callback: SizeT) -> Option<Hwnd> {
    let [b0, b1, b2, b3, ..] = callback.0.to_le_bytes();
    let callback = u32::from_le_bytes([b0, b1, b2, b3]);
    (callback_kind(flags) == CallbackKind::Window && callback != 0).then_some(Hwnd(callback))
}

/// HWAVEIN と HMIDIIN の出力先に 0 を書く。
fn clear(guest: &mut Guest<'_>, out: Va) -> Result<(), Halt> {
    refuse_fault(guest.write_words(out, &[0]), RecordCase::UnwritableInputHandle)
}

/// waveInOpen の続き: 窓を調べる前の呼び出しか、midiInOpen の確かめの終わり。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Waiting {
    /// waveInOpen の窓を調べた後。
    Wave(Request),
    /// midiInOpen の窓を調べた後 (HMIDIIN の出力先)。
    Midi(Va),
}

const fn done(value: u32) -> Step<Asked, Waiting> {
    Step::Done(Answer::new(value))
}

/// waveInOpen の、窓の確かめの後の確かめ。
fn wave_checked(mut guest: Guest<'_>, Request { out, device, format, flags }: Request) -> Result<Step<Asked, Waiting>, Halt> {
    if format.get() == 0 {
        return Ok(done(INVALPARAM));
    }
    if flags & WAVE_UNACCEPTED != 0 {
        return Ok(done(INVALFLAG));
    }
    let query = flags & QUERY != 0;
    if !query && out.get() == 0 {
        return Ok(done(INVALPARAM));
    }
    if flags & MAPPED != 0 && device == WAVE_MAPPER {
        return Ok(done(INVALFLAG));
    }
    if !query {
        clear(&mut guest, out)?;
    }
    Ok(done(BADDEVICEID))
}

/// `waveInOpen` の引数。
pub type WaveArgs = (Va, DeviceNumber, Va, SizeT, SizeT, Flags);

/// `waveInOpen(出力先, 装置の番号, 形式, 知らせ先, 値, 指定)`。
///
/// # 契約
/// - 拒む: 書けない出力先
/// - 後: 無い窓への知らせか形式が NULL なら MMSYSERR_INVALPARAM、受けない指定なら MMSYSERR_INVALFLAG、問い合わせでないのに出力先が NULL なら MMSYSERR_INVALPARAM、WAVE_MAPPER に WAVE_MAPPED なら MMSYSERR_INVALFLAG、他は (問い合わせでなければ出力先に 0 を書いて) MMSYSERR_BADDEVICEID @test(prop_no_input_can_be_opened) @test(sake::guests recording::the_default_host_matches_windows)
pub struct WaveInOpen;

impl Operation for WaveInOpen {
    type Args = WaveArgs;
    type State<'a> = Guest<'a>;
    type Ask = Asked;
    type Next = Waiting;

    fn start(guest: Guest<'_>, (out, device, format, callback, _instance, Flags(flags)): WaveArgs) -> Result<Step<Asked, Waiting>, Halt> {
        let request = Request { out, device: device.0, format, flags };
        match window_of(flags, callback) {
            Some(hwnd) => Ok(Step::Ask(Asked::Window(hwnd), Waiting::Wave(request))),
            None => wave_checked(guest, request),
        }
    }

    fn resume(guest: Guest<'_>, next: Waiting, exists: bool) -> Result<Step<Asked, Waiting>, Halt> {
        match (next, exists) {
            (Waiting::Wave(_), false) => Ok(done(INVALPARAM)),
            (Waiting::Wave(request), true) => wave_checked(guest, request),
            (Waiting::Midi(_), _) => Err(Halt::Broken(Broken::State("waveInOpen の続きと答えが合わない"))),
        }
    }
}

/// `midiInOpen` の引数。
pub type MidiArgs = (Va, DeviceNumber, SizeT, SizeT, Flags);

/// `midiInOpen(出力先, 装置の番号, 知らせ先, 値, 指定)`。
///
/// # 契約
/// - 拒む: 書けない出力先
/// - 後: 出力先が NULL なら MMSYSERR_INVALPARAM、受けない指定なら MMSYSERR_INVALFLAG、無い窓への知らせなら MMSYSERR_INVALPARAM、他は出力先に 0 を書いて MMSYSERR_BADDEVICEID @test(prop_no_input_can_be_opened) @test(sake::guests recording::the_default_host_matches_windows)
pub struct MidiInOpen;

impl Operation for MidiInOpen {
    type Args = MidiArgs;
    type State<'a> = Guest<'a>;
    type Ask = Asked;
    type Next = Waiting;

    fn start(mut guest: Guest<'_>, (out, _device, callback, _instance, Flags(flags)): MidiArgs) -> Result<Step<Asked, Waiting>, Halt> {
        if out.get() == 0 {
            return Ok(done(INVALPARAM));
        }
        if flags & MIDI_UNACCEPTED != 0 {
            return Ok(done(INVALFLAG));
        }
        match window_of(flags, callback) {
            Some(hwnd) => Ok(Step::Ask(Asked::Window(hwnd), Waiting::Midi(out))),
            None => {
                clear(&mut guest, out)?;
                Ok(done(BADDEVICEID))
            }
        }
    }

    fn resume(mut guest: Guest<'_>, next: Waiting, exists: bool) -> Result<Step<Asked, Waiting>, Halt> {
        match (next, exists) {
            (Waiting::Midi(_), false) => Ok(done(INVALPARAM)),
            (Waiting::Midi(out), true) => {
                clear(&mut guest, out)?;
                Ok(done(BADDEVICEID))
            }
            (Waiting::Wave(_), _) => Err(Halt::Broken(Broken::State("midiInOpen の続きと答えが合わない"))),
        }
    }
}
