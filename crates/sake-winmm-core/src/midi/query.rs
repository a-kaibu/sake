//! midiOut の、装置の数・能力・音量・番号を答える関数と midiOutMessage。

use sake_winapi::args::{DataLength, DeviceNumber, Flags, Handle};
use sake_winapi::encoding::Encoding;
use sake_winapi::guest::Va;
use sake_winapi::portable::SizeT;
use sake_winapi::step::{Halt, Operation, Step, refuse_fault};

use super::calls::{Midi, Told, Waiting, Wanting, delivering, done, gain, midi, resumed, store};
use super::cases::MidiCase;
use super::{BADDEVICEID, INVALHANDLE, INVALPARAM, NODRIVER, NOERROR, NOTSUPPORTED, Port, Ports, Route, caps};

/// 音量の関数の指す先。開いた装置でない値は、NULL なら MMSYSERR_NODRIVER、他は MMSYSERR_BADDEVICEID。
fn volume_route(ports: &Ports, handle: Handle) -> Result<Port, u32> {
    ports.port(handle.0).ok_or(if handle.0 == 0 { NODRIVER } else { BADDEVICEID })
}

fn get_volume(mut state: Midi<'_>, (handle, out): (Handle, Va)) -> Result<Step<Wanting, Waiting>, Halt> {
    let port = match volume_route(state.ports, handle) {
        Ok(port) => port,
        Err(code) => return Ok(done(code)),
    };
    if out.get() == 0 {
        return Ok(done(INVALPARAM));
    }
    store(&mut state.guest, out, state.ports.volume(port.route), MidiCase::UnwritableMidiResult)?;
    Ok(done(NOERROR))
}

fn set_volume(state: Midi<'_>, (handle, Flags(volume)): (Handle, Flags)) -> Result<Step<Wanting, Waiting>, Halt> {
    let port = match volume_route(state.ports, handle) {
        Ok(port) => port,
        Err(code) => return Ok(done(code)),
    };
    let level = state.ports.set_volume(port.route, volume);
    Ok(delivering(vec![gain(port, level)], None, NOERROR))
}

fn get_id(mut state: Midi<'_>, (handle, out): (Handle, Va)) -> Result<Step<Wanting, Waiting>, Halt> {
    let Some(port) = state.ports.port(handle.0) else { return Ok(done(INVALHANDLE)) };
    if out.get() == 0 {
        return Ok(done(INVALPARAM));
    }
    store(&mut state.guest, out, port.route.id(), MidiCase::UnwritableMidiResult)?;
    Ok(done(NOERROR))
}

fn driver_message(state: Midi<'_>, (handle, Flags(message), _, _): (Handle, Flags, SizeT, SizeT)) -> Result<Step<Wanting, Waiting>, Halt> {
    if state.ports.port(handle.0).is_none() {
        return Err(Halt::Refused(MidiCase::ClosedHandleMessage.into()));
    }
    // ドライバー独自の知らせ (DRV_USER より上) は、合成器が受けない。
    if message < 0x4000 {
        return Err(Halt::Refused(MidiCase::OtherDriverMessage.into()));
    }
    Ok(done(NOTSUPPORTED))
}

fn count(state: &Midi<'_>) -> u32 {
    u32::from(state.sounds)
}

fn num_devs(state: Midi<'_>, (): ()) -> Result<Step<Wanting, Waiting>, Halt> {
    Ok(done(count(&state)))
}

/// `midiOutGetDevCapsA`・`W` の引数。
pub type CapsArgs = (DeviceNumber, Va, DataLength);

fn dev_caps(mut state: Midi<'_>, (device, out, size): CapsArgs, encoding: Encoding) -> Result<Step<Wanting, Waiting>, Halt> {
    if out.get() == 0 {
        return Ok(done(INVALPARAM));
    }
    let Some(route) = Route::of(device.0).filter(|_| state.sounds) else {
        if state.ports.port(device.0).is_some() {
            return Err(Halt::Refused(MidiCase::DeviceNumberAsHandle.into()));
        }
        return Ok(done(BADDEVICEID));
    };
    let bytes = caps::bytes(route, encoding);
    let length = bytes.len().min(sake_num::host_len(size.0));
    if let Some(head) = bytes.get(..length).filter(|head| !head.is_empty()) {
        refuse_fault(state.guest.write(out, head), MidiCase::UnwritableMidiCaps)?;
    }
    Ok(done(NOERROR))
}

fn caps_a(state: Midi<'_>, args: CapsArgs) -> Result<Step<Wanting, Waiting>, Halt> {
    dev_caps(state, args, Encoding::Ansi)
}

fn caps_w(state: Midi<'_>, args: CapsArgs) -> Result<Step<Wanting, Waiting>, Halt> {
    dev_caps(state, args, Encoding::Wide)
}

midi!(
    /// `midiOutGetNumDevs`。
    GetNumDevs, (), num_devs
);
midi!(
    /// `midiOutGetDevCapsA`。
    GetDevCapsA, CapsArgs, caps_a
);
midi!(
    /// `midiOutGetDevCapsW`。
    GetDevCapsW, CapsArgs, caps_w
);
midi!(
    /// `midiOutGetVolume`。
    GetVolume, (Handle, Va), get_volume
);
midi!(
    /// `midiOutSetVolume`。
    SetVolume, (Handle, Flags), set_volume
);
midi!(
    /// `midiOutGetID`。
    GetId, (Handle, Va), get_id
);
midi!(
    /// `midiOutMessage`。
    Message, (Handle, Flags, SizeT, SizeT), driver_message
);
