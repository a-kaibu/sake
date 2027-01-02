//! midiOut の処理: 何を順に確かめ、何をホストと呼んだ側へ知らせるか (guest/midiout.golden)。

use kome::Instant;
use sake_core::end::Broken;
use sake_host::{Sound, SoundStream};
use sake_save::Save;
use sake_winapi::args::{DataLength, DeviceNumber, Flags, Handle, Hwnd};
use sake_winapi::encoding::Encoding;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::SizeT;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};

use super::cases::MidiCase;
use super::{ALLOCATED, BADDEVICEID, INVALFLAG, INVALHANDLE, INVALPARAM, MOM_CLOSE, MOM_OPEN, NODRIVER, NOERROR, NOTSUPPORTED, Notify, Port, Ports, Route, caps, message};
use crate::flags::{CallbackKind, callback_kind};
use crate::wave::effects::Notice;

/// midiOutOpen が受ける指定: 知らせ方 (CALLBACK_TYPEMASK) と MIDI_IO_STATUS。
const ACCEPTED: u32 = 0x0007_0020;

/// 処理が借りる状態。
pub struct Midi<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// midiOut の状態。
    pub ports: &'a mut Ports,
    /// 音の装置がある。
    pub sounds: bool,
    /// 今の時刻。
    pub now: Instant,
}

/// 処理が外へ頼むこと。
#[derive(Clone, Debug)]
pub enum Wanting {
    /// 窓があるかを調べる。
    Window(Hwnd),
    /// 新しい HMIDIOUT。
    Handle,
    /// ホストへ音の知らせを渡してから、呼んだ側へ知らせる。
    Deliver {
        /// 音の知らせ。
        sounds: Vec<Sound>,
        /// 通知の仕方と中身。
        notice: Option<(Notify, Notice)>,
    },
}

/// 頼みの答え。
#[derive(Clone, Copy, Debug)]
pub enum Told {
    /// 窓がある。
    Window(bool),
    /// 新しい HMIDIOUT。
    Handle(u32),
    /// 届けた。
    Done,
}

impl Ask for Wanting {
    type Reply = Told;
}

/// midiOutOpen の持ち越す呼び出し。
#[derive(Clone, Copy, Debug, Save)]
pub struct Request {
    out: Va,
    device: u32,
    notify: Notify,
}

/// 続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Waiting {
    /// 窓を調べた後。
    Window(Request),
    /// HMIDIOUT を決めた後。
    Handle(Request, Route),
    /// 知らせを届けた後に返す答え。
    Delivered(Answer),
}

/// `code` を答える。
pub(super) const fn done(code: u32) -> Step<Wanting, Waiting> {
    Step::Done(Answer::new(code))
}

/// `sounds` をホストへ渡し、`notice` を届けてから `code` を答える。
pub(super) const fn delivering(sounds: Vec<Sound>, notice: Option<(Notify, Notice)>, code: u32) -> Step<Wanting, Waiting> {
    Step::Ask(Wanting::Deliver { sounds, notice }, Waiting::Delivered(Answer::new(code)))
}

/// 装置 `port` の通知。
pub(super) const fn notice(port: Port, message: u32, param: u32) -> Option<(Notify, Notice)> {
    Some((port.notify, Notice { message, handle: port.handle, param }))
}

/// 装置へ送るバイトの知らせ。
pub(super) const fn sent(port: Port, at: Instant, bytes: Vec<u8>) -> Sound {
    Sound::Midi { stream: SoundStream(port.handle), at, bytes }
}

/// 装置の音量の知らせ。
const fn gain(port: Port, volume: u32) -> Sound {
    let [a, b, c, d] = volume.to_le_bytes();
    Sound::Gain { stream: SoundStream(port.handle), left: u16::from_le_bytes([a, b]), right: u16::from_le_bytes([c, d]) }
}

/// 語 `word` を `at` に書く。
pub(super) fn store(guest: &mut Guest<'_>, at: Va, word: u32, case: MidiCase) -> Result<(), Halt> {
    refuse_fault(guest.write_words(at, &[word]), case)
}

/// 開く前の確かめを終えて、装置を決める。
fn checked(state: &Midi<'_>, request: Request) -> Step<Wanting, Waiting> {
    let Some(route) = Route::of(request.device).filter(|_| state.sounds) else { return done(BADDEVICEID) };
    if state.ports.open.is_some() {
        return done(ALLOCATED);
    }
    Step::Ask(Wanting::Handle, Waiting::Handle(request, route))
}

/// `midiOutOpen` の引数。
pub type OpenArgs = (Va, DeviceNumber, SizeT, SizeT, Flags);

fn open(mut state: Midi<'_>, (out, device, callback, instance, flags): OpenArgs) -> Result<Step<Wanting, Waiting>, Halt> {
    // 手続きの番地・ハンドル・スレッドの番号は 4 GiB の下にある (DWORD_PTR の下の半分)。
    let [b0, b1, b2, b3, ..] = callback.0.to_le_bytes();
    let callback = u32::from_le_bytes([b0, b1, b2, b3]);
    if out.get() == 0 {
        return Ok(done(INVALPARAM));
    }
    store(&mut state.guest, out, 0, MidiCase::UnwritableMidiResult)?;
    if flags.0 & !ACCEPTED != 0 {
        return Ok(done(INVALFLAG));
    }
    let mut request = Request { out, device: device.0, notify: Notify::Nothing };
    request.notify = match callback_kind(flags.0) {
        CallbackKind::Nothing => Notify::Nothing,
        CallbackKind::Event => Notify::Event(Handle(callback)),
        CallbackKind::Thread => Notify::Thread(callback),
        CallbackKind::Function | CallbackKind::Window if callback == 0 => Notify::Nothing,
        CallbackKind::Function => Notify::Function { proc_addr: callback, instance: instance.0 },
        CallbackKind::Window => {
            request.notify = Notify::Window(Hwnd(callback));
            return Ok(Step::Ask(Wanting::Window(Hwnd(callback)), Waiting::Window(request)));
        }
    };
    Ok(checked(&state, request))
}

pub(super) fn resumed(mut state: Midi<'_>, next: Waiting, told: Told) -> Result<Step<Wanting, Waiting>, Halt> {
    Ok(match (next, told) {
        (Waiting::Window(_), Told::Window(false)) => done(INVALPARAM),
        (Waiting::Window(request), Told::Window(true)) => checked(&state, request),
        (Waiting::Handle(request, route), Told::Handle(handle)) => {
            store(&mut state.guest, request.out, handle, MidiCase::UnwritableMidiResult)?;
            let port = Port { handle, route, notify: request.notify, running: None };
            state.ports.open = Some(port);
            let volume = state.ports.volume(route);
            let sounds = if volume == u32::MAX { Vec::new() } else { vec![gain(port, volume)] };
            delivering(sounds, notice(port, MOM_OPEN, 0), NOERROR)
        }
        (Waiting::Delivered(answer), Told::Done) => Step::Done(answer),
        _ => return Err(Halt::Broken(Broken::State("midiOut の頼みと答えが違う"))),
    })
}

fn close(state: Midi<'_>, (handle,): (Handle,)) -> Result<Step<Wanting, Waiting>, Halt> {
    let Some(port) = state.ports.port(handle.0) else { return Ok(done(INVALHANDLE)) };
    state.ports.open = None;
    let sounds = vec![Sound::Close { stream: SoundStream(port.handle) }];
    Ok(delivering(sounds, notice(port, MOM_CLOSE, 0), NOERROR))
}

fn short(state: Midi<'_>, (handle, Flags(word)): (Handle, Flags)) -> Result<Step<Wanting, Waiting>, Halt> {
    let Some(mut port) = state.ports.port(handle.0) else { return Ok(done(INVALHANDLE)) };
    let bytes = message::short(word, &mut port.running);
    state.ports.open = Some(port);
    Ok(if bytes.is_empty() { done(NOERROR) } else { delivering(vec![sent(port, state.now, bytes)], None, NOERROR) })
}

fn reset(state: Midi<'_>, (handle,): (Handle,)) -> Result<Step<Wanting, Waiting>, Halt> {
    let Some(mut port) = state.ports.port(handle.0) else { return Ok(done(INVALHANDLE)) };
    port.running = None;
    state.ports.open = Some(port);
    let sounds = message::reset().into_iter().map(|bytes| sent(port, state.now, bytes)).collect();
    Ok(delivering(sounds, None, NOERROR))
}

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

/// `midiOut` の関数の処理の型。
macro_rules! midi {
    ($(#[$doc:meta])* $name:ident, $args:ty, $start:path) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Midi<'a>;
            type Ask = Wanting;
            type Next = Waiting;

            fn start(state: Midi<'_>, args: $args) -> Result<Step<Wanting, Waiting>, Halt> {
                $start(state, args)
            }

            fn resume(state: Midi<'_>, next: Waiting, told: Told) -> Result<Step<Wanting, Waiting>, Halt> {
                resumed(state, next, told)
            }
        }
    };
}
pub(super) use midi;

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
    /// `midiOutOpen`。
    Open, OpenArgs, open
);
midi!(
    /// `midiOutClose`。
    Close, (Handle,), close
);
midi!(
    /// `midiOutShortMsg`。
    ShortMsg, (Handle, Flags), short
);
midi!(
    /// `midiOutReset`。
    Reset, (Handle,), reset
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
