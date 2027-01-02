//! MIDIHDR を読み、準備し、長いメッセージを送る (32 ビットの形)。

use sake_winapi::args::{DataLength, Handle};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Halt, Operation, Step, refuse_fault};

use super::calls::{Midi, Told, Waiting, Wanting, delivering, done, notice, resumed, sent, store, midi};
use super::cases::MidiCase;
use super::{INVALHANDLE, INVALPARAM, MOM_DONE, NOERROR, UNPREPARED};
use crate::wave::header::{DONE, PREPARED};

/// MIDIHDR の大きさ。
const SIZE: u32 = 64;
/// 受けない大きさ (guest/midiout.golden)。
const SMALL: u32 = 16;
/// dwFlags の位置。
const FLAGS: u32 = 16;
/// 長いメッセージの上限 (これより大きい一度の送り出しは扱わない)。
const LARGEST: u32 = 1 << 24;

/// 読んだ MIDIHDR。
struct Header {
    data: u32,
    length: u32,
    flags: u32,
}

/// `at` の大きさ `size` の MIDIHDR。NULL と小さすぎる大きさは MMSYSERR_INVALPARAM。
fn header(guest: &mut Guest<'_>, at: Va, size: DataLength) -> Result<Option<Header>, Halt> {
    if size.0 <= SMALL || at.get() == 0 {
        return Ok(None);
    }
    if size.0 < SIZE {
        return Err(Halt::Refused(MidiCase::MidiHeaderSize.into()));
    }
    let [data, length, _, _, flags] = refuse_fault(guest.words::<5>(at), MidiCase::UnreadableMidiHeader)?;
    Ok(Some(Header { data, length, flags }))
}

/// dwFlags を `flags` にする。
fn set_flags(guest: &mut Guest<'_>, at: Va, flags: u32) -> Result<(), Halt> {
    store(guest, at.wrapping_add(FLAGS), flags, MidiCase::UnwritableMidiHeader)
}

/// ヘッダの関数の引数。
pub type HeaderArgs = (Handle, Va, DataLength);

/// 開いている装置のヘッダの dwFlags を `change` の値にする。`change` の拒む値は、その番号を答える。
fn marked(mut state: Midi<'_>, (handle, at, size): HeaderArgs, change: fn(u32) -> Result<u32, u32>) -> Result<Step<Wanting, Waiting>, Halt> {
    if state.ports.port(handle.0).is_none() {
        return Ok(done(INVALHANDLE));
    }
    let Some(found) = header(&mut state.guest, at, size)? else { return Ok(done(INVALPARAM)) };
    match change(found.flags) {
        Ok(flags) => {
            if flags != found.flags {
                set_flags(&mut state.guest, at, flags)?;
            }
            Ok(done(NOERROR))
        }
        Err(code) => Ok(done(code)),
    }
}

fn prepare(state: Midi<'_>, args: HeaderArgs) -> Result<Step<Wanting, Waiting>, Halt> {
    marked(state, args, |flags| if flags & !(DONE | PREPARED) == 0 { Ok(flags | PREPARED) } else { Err(INVALPARAM) })
}

fn unprepare(state: Midi<'_>, args: HeaderArgs) -> Result<Step<Wanting, Waiting>, Halt> {
    marked(state, args, |flags| Ok(flags & !PREPARED))
}

fn long(mut state: Midi<'_>, (handle, at, size): HeaderArgs) -> Result<Step<Wanting, Waiting>, Halt> {
    // 準備していないヘッダは、装置を確かめる前に拒む。
    let Some(found) = header(&mut state.guest, at, size)? else { return Ok(done(INVALPARAM)) };
    if found.flags & PREPARED == 0 {
        return Ok(done(UNPREPARED));
    }
    let Some(port) = state.ports.port(handle.0) else { return Ok(done(INVALHANDLE)) };
    if found.length == 0 {
        return Ok(done(INVALPARAM));
    }
    if found.length > LARGEST {
        return Err(Halt::Refused(MidiCase::LongDataTooLarge.into()));
    }
    let bytes = refuse_fault(state.guest.read_vec(Va::new(found.data), sake_num::host_len(found.length)), MidiCase::UnreadableMidiData)?;
    set_flags(&mut state.guest, at, found.flags | DONE)?;
    Ok(delivering(vec![sent(port, state.now, bytes)], notice(port, MOM_DONE, at.get()), NOERROR))
}

midi!(
    /// `midiOutPrepareHeader`。
    PrepareHeader, HeaderArgs, prepare
);
midi!(
    /// `midiOutUnprepareHeader`。
    UnprepareHeader, HeaderArgs, unprepare
);
midi!(
    /// `midiOutLongMsg`。
    LongMsg, HeaderArgs, long
);
