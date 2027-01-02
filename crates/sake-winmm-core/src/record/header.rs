//! waveIn と midiIn のヘッダの関数。装置は開けないので、ヘッダの中身を確かめた後はどのハンドルも拒む。

use sake_winapi::args::{DataLength, Handle};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::cases::RecordCase;
use super::{INVALHANDLE, INVALPARAM, Input, NOERROR};
use crate::wave::header::PREPARED;

/// WAVERR_STILLPLAYING・WAVERR_UNPREPARED。
const WAVE_BUSY: u32 = 33;
const WAVE_UNPREPARED: u32 = 34;
/// MIDIERR_UNPREPARED・MIDIERR_STILLPLAYING。
const MIDI_UNPREPARED: u32 = 64;
const MIDI_BUSY: u32 = 65;
/// dwFlags の位置。
const FLAGS_AT: u32 = 16;

impl Input {
    /// 受けるヘッダの最小の大きさ。
    const fn smallest(self) -> u32 {
        match self {
            Input::Wave => 32,
            Input::Midi => 28,
        }
    }

    /// 受ける dwFlags のビット。
    const fn accepted(self) -> u32 {
        match self {
            Input::Wave => 0x1F,
            Input::Midi => 0x2F,
        }
    }

    /// 装置の列にあるヘッダの dwFlags のビット (WHDR_INQUEUE と MHDR_INQUEUE)。
    const fn queued(self) -> u32 {
        match self {
            Input::Wave => 0x10,
            Input::Midi => 0x04,
        }
    }
}

/// ヘッダの関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Call {
    /// 準備する。
    Prepare,
    /// 準備を解く。
    Unprepare,
    /// 装置へ足す。
    Add,
}

/// 受ける大きさと dwFlags のヘッダの答え。
const fn judged(input: Input, call: Call, flags: u32) -> u32 {
    let prepared = flags & PREPARED != 0;
    let queued = flags & input.queued() != 0;
    match (input, call) {
        (_, Call::Prepare) => {
            if prepared {
                NOERROR
            } else {
                INVALHANDLE
            }
        }
        // waveIn は準備していなくても、列にあれば拒む。
        (Input::Wave, Call::Unprepare) => match (queued, prepared) {
            (true, _) => WAVE_BUSY,
            (false, true) => INVALHANDLE,
            (false, false) => NOERROR,
        },
        (Input::Midi, Call::Unprepare) => match (prepared, queued) {
            (false, _) => NOERROR,
            (true, true) => MIDI_BUSY,
            (true, false) => INVALHANDLE,
        },
        (Input::Wave, Call::Add) => match (prepared, queued) {
            (false, _) => WAVE_UNPREPARED,
            (true, true) => WAVE_BUSY,
            (true, false) => INVALHANDLE,
        },
        (Input::Midi, Call::Add) => match (prepared, queued) {
            (false, _) => MIDI_UNPREPARED,
            (true, true) => MIDI_BUSY,
            (true, false) => INVALHANDLE,
        },
    }
}

/// ヘッダの関数の引数。
pub type HeaderArgs = (Handle, Va, DataLength);

fn checked(mut guest: Guest<'_>, input: Input, call: Call, (_, at, size): HeaderArgs) -> Result<Answer, Halt> {
    if at.get() == 0 || size.0 < input.smallest() {
        return Ok(Answer::new(INVALPARAM));
    }
    let [flags] = refuse_fault(guest.words::<1>(at.wrapping_add(FLAGS_AT)), RecordCase::UnreadableInputHeader)?;
    if flags & !input.accepted() != 0 {
        return Ok(Answer::new(INVALPARAM));
    }
    // 準備は、準備していないヘッダの dwFlags を 0 にしてから装置へ渡す (装置が無くても)。
    if call == Call::Prepare && flags & PREPARED == 0 && flags != 0 {
        refuse_fault(guest.write_words(at.wrapping_add(FLAGS_AT), &[0]), RecordCase::UnwritableInputHeader)?;
    }
    Ok(Answer::new(judged(input, call, flags)))
}

macro_rules! header {
    ($(#[$doc:meta])* $name:ident, $input:ident, $call:ident) => {
        $(#[$doc])*
        ///
        /// # 契約
        /// - 拒む: 読めないか書けないヘッダ
        /// - 後: NULL・小さい大きさ・受けない dwFlags は MMSYSERR_INVALPARAM、他は dwFlags で決まる番号。準備していないヘッダの準備は dwFlags を 0 にする @test(prop_headers_are_judged_by_their_flags) @test(sake::guests recording::the_default_host_matches_windows)
        ///
        /// # Errors
        ///
        /// 読めないか書けないヘッダ。
        pub fn $name(guest: Guest<'_>, args: HeaderArgs) -> Result<Answer, Halt> {
            checked(guest, Input::$input, Call::$call, args)
        }
    };
}

header!(
    /// `waveInPrepareHeader`。
    wave_in_prepare_header, Wave, Prepare
);
header!(
    /// `waveInUnprepareHeader`。
    wave_in_unprepare_header, Wave, Unprepare
);
header!(
    /// `waveInAddBuffer`。
    wave_in_add_buffer, Wave, Add
);
header!(
    /// `midiInPrepareHeader`。
    midi_in_prepare_header, Midi, Prepare
);
header!(
    /// `midiInUnprepareHeader`。
    midi_in_unprepare_header, Midi, Unprepare
);
header!(
    /// `midiInAddBuffer`。
    midi_in_add_buffer, Midi, Add
);
