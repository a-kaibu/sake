//! waveInGetDevCaps と midiInGetDevCaps。装置は無いが、WAVE_MAPPER は能力を答える。

use sake_winapi::args::DataLength;
use sake_winapi::encoding::Encoding;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::SizeT;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::cases::RecordCase;
use super::{BADDEVICEID, INVALPARAM, Input, NOERROR};
use crate::wave::open::WAVE_MAPPER;

/// WAVEINCAPSA の後に GUID の 3 つ (0) を続けた大きさと、WAVEINCAPSW の大きさ。
const ANSI_LEN: usize = 96;
const WIDE_LEN: usize = 80;
/// szPname の文字の数。
const PNAME_LEN: usize = 32;
/// wMid (Microsoft = 1) と wPid (WAVE_MAPPER = 2)、vDriverVersion。
const IDS: u32 = 0x0002_0001;
const VERSION: u32 = 0x0500;
/// dwFormats と、wChannels (2) と wReserved1 (0) の語。
const FORMATS: u32 = 0x000F_FFFF;
const CHANNELS: u32 = 2;

/// WAVE_MAPPER の能力のバイト。
fn mapper(chars: Encoding) -> Vec<u8> {
    let mut out: Vec<u8> = [IDS, VERSION].iter().flat_map(|word| word.to_le_bytes()).collect();
    let units = "Microsoft Sound Mapper".encode_utf16().chain(std::iter::repeat(0)).take(PNAME_LEN);
    out.extend(units.map(u16::to_le_bytes).flat_map(|[low, high]| match chars {
        Encoding::Ansi => vec![low],
        Encoding::Wide => vec![low, high],
    }));
    out.extend([FORMATS, CHANNELS].iter().flat_map(|word| word.to_le_bytes()));
    let length = match chars {
        Encoding::Ansi => ANSI_LEN,
        Encoding::Wide => WIDE_LEN,
    };
    out.resize(length, 0);
    out
}

/// 能力の引数。
pub type CapsArgs = (SizeT, Va, DataLength);

/// 大きさ 0、NULL の順に調べ、waveIn の WAVE_MAPPER だけが能力を写す。
fn dev_caps(mut guest: Guest<'_>, input: Input, chars: Encoding, (device, out, size): CapsArgs) -> Result<Answer, Halt> {
    if size.0 == 0 {
        return Ok(Answer::new(NOERROR));
    }
    if out.get() == 0 {
        return Ok(Answer::new(INVALPARAM));
    }
    if input != Input::Wave || device.0 != u64::from(WAVE_MAPPER) {
        return Ok(Answer::new(BADDEVICEID));
    }
    let bytes: Vec<u8> = mapper(chars).into_iter().zip(0..size.0).map(|(byte, _)| byte).collect();
    refuse_fault(guest.write(out, &bytes), RecordCase::UnwritableInputCaps)?;
    Ok(Answer::new(NOERROR))
}

/// `waveInGetDevCapsA(装置, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: 書けない入れ物
/// - 後: 大きさ 0 は MMSYSERR_NOERROR、NULL は MMSYSERR_INVALPARAM、WAVE_MAPPER は能力の初めの大きさ分を写し、他の番号は MMSYSERR_BADDEVICEID @test(prop_only_the_mapper_has_caps) @test(sake::guests recording::the_default_host_matches_windows)
///
/// # Errors
///
/// 書けない入れ物。
pub fn wave_in_get_dev_caps_a(guest: Guest<'_>, args: CapsArgs) -> Result<Answer, Halt> {
    dev_caps(guest, Input::Wave, Encoding::Ansi, args)
}

/// `waveInGetDevCapsW(装置, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: 書けない入れ物
/// - 後: [`wave_in_get_dev_caps_a`] の WAVEINCAPSW @test(prop_only_the_mapper_has_caps) @test(sake::guests recording::the_default_host_matches_windows)
///
/// # Errors
///
/// 書けない入れ物。
pub fn wave_in_get_dev_caps_w(guest: Guest<'_>, args: CapsArgs) -> Result<Answer, Halt> {
    dev_caps(guest, Input::Wave, Encoding::Wide, args)
}

/// `midiInGetDevCapsA` と `W`。MIDI の WAVE_MAPPER は無い。
///
/// # 契約
/// - 後: 大きさ 0 は MMSYSERR_NOERROR、NULL は MMSYSERR_INVALPARAM、他はどの番号も MMSYSERR_BADDEVICEID @test(prop_only_the_mapper_has_caps) @test(sake::guests recording::the_default_host_matches_windows)
///
/// # Errors
///
/// 止まらない。
pub fn midi_in_get_dev_caps(guest: Guest<'_>, args: CapsArgs) -> Result<Answer, Halt> {
    dev_caps(guest, Input::Midi, Encoding::Ansi, args)
}
