//! 構造体の命令 (`mciSendCommandA`・`W`)。装置は WAVE と動画。

use sake_kernel32_core::files::chars::Chars;
use sake_winapi::args::{DeviceNumber, MessageNumber};
use sake_winapi::portable::{MciParamsAt, SizeT};
use sake_winapi::step::{Answer, Operation, Step};

use super::{After, Desk, MciAsk, MciReply, Move, Next, OpenCall, Then, movie, proceed, resumed, settled, wave};
use crate::command::route::{Call, Route, route};
use crate::command::{self, Asked, Message, WaveCommand, refused};
use crate::effect::Effects;
use crate::flags::without_wait;
use crate::mci::{MciCase, WAVEAUDIO};
use crate::mciparams::{CAPABILITY, OPEN, Params, STATUS, address};
use crate::route::Devices;
use crate::table::{taken, wave_kind};
use crate::wave::run::{self, Modes, Outcome};
use crate::wave::status::DEVTYPE_WAVEFORM_AUDIO;

const OPEN_ELEMENT: u32 = 0x0200;
const OPEN_ALIAS: u32 = 0x0400;
const OPEN_TYPE_ID: u32 = 0x1000;
const OPEN_TYPE: u32 = 0x2000;
/// 動画の装置の種類の名前。
const MPEGVIDEO: &str = "mpegvideo";

/// 呼び出しの引数。
type Args = (DeviceNumber, MessageNumber, SizeT, MciParamsAt);

/// 構造体の命令を始める。
fn send(mut desk: Desk<'_>, chars: Chars, (id, message, flags, param): Args) -> Move {
    let desk = &mut desk;
    // fdwCommand は番地の幅。定義された旗はどれも下の 32 ビットにある。
    let flags = u32::try_from(flags.0).map_err(|_| refused(MciCase::UnmeasuredMciFlags))?;
    let params = Params { width: param.width(), at: sake_winapi::guest::Va::new(param.at().get()) };
    let devices = Devices { waves: &*desk.waves, movie_open: desk.movies.any_open(), thread: desk.thread };
    match route(&devices, desk.movies, Call { id: id.0, message: message.0, chars })? {
        Route::Open => open(desk, chars, (id.0, flags), params),
        Route::Wave => wave_message(desk, params, id.0, Message { number: message.0, flags }),
        Route::Movie => movie::command(desk, params, Message { number: message.0, flags }),
        Route::Answer(value) => Ok(Step::Done(Answer::new(value))),
    }
}

/// 開いている WAVE の装置への構造体の命令。
fn wave_message(desk: &mut Desk<'_>, params: Params, id: u32, message: Message) -> Move {
    let Asked { command, wait, notify } = match command::wave_command(&mut desk.guest, params, message)? {
        Ok(asked) => asked,
        Err(code) => return Ok(Step::Done(settled(Err(code)))),
    };
    let mut effects = Effects::default();
    let then = match run::run(desk.waves, id, command, Modes { notify, wait }, desk.now, &mut effects)? {
        Outcome::Done(Ok(())) if wait && matches!(command, WaveCommand::Play(_)) => Then::Wait { id, then: crate::wave::decks::Waited::Answer },
        Outcome::Done(result) => Then::Answer(settled(result)),
        Outcome::Value(value) => {
            let fields: &[_] = if matches!(command, WaveCommand::Capability(_)) { &CAPABILITY } else { &STATUS };
            movie::write_field(desk, params, (fields, 1), value)?;
            Then::Answer(settled(Ok(())))
        }
    };
    proceed(desk, effects, then)
}

/// MCI_OPEN の構造体を読んで装置を開き始める。
fn open(desk: &mut Desk<'_>, chars: Chars, (id, flags): (u32, u32), params: Params) -> Move {
    let plain = without_wait(flags);
    if id != 0 || plain & OPEN_ELEMENT == 0 || plain & !(OPEN_ELEMENT | OPEN_ALIAS | OPEN_TYPE | OPEN_TYPE_ID) != 0 {
        return Err(refused(MciCase::UnmeasuredMciFlags));
    }
    let [_, _, kind, element, alias] = params.read::<5>(&mut desk.guest, &OPEN)?;
    let call = OpenCall { answer: address(params.width, params.at, &OPEN, 1), element, alias, flags, chars };
    match (plain & OPEN_TYPE != 0, plain & OPEN_TYPE_ID != 0) {
        (true, true) if kind == DEVTYPE_WAVEFORM_AUDIO => kind_known(call, Some(WAVEAUDIO.to_owned())),
        (true, false) => Ok(Step::Ask(MciAsk::Text { at: kind, chars }, Next::Kind(call))),
        (false, false) => kind_known(call, None),
        (true | false, true) => Err(refused(MciCase::UnmeasuredMciFlags)),
    }
}

/// 装置の種類の名前が分かった。
pub(super) fn kind_known(call: OpenCall, kind: Option<String>) -> Move {
    if kind.as_deref().is_some_and(|kind| kind.eq_ignore_ascii_case(MPEGVIDEO)) {
        return if call.chars == Chars::Ansi && call.flags == OPEN_ELEMENT | OPEN_TYPE {
            Ok(Step::Ask(MciAsk::MoviePath(call.element), Next::MovieNamed { answer: call.answer }))
        } else {
            Err(refused(MciCase::WideMovieCommand))
        };
    }
    Ok(Step::Ask(MciAsk::Text { at: call.element, chars: call.chars }, Next::File(call, kind)))
}

/// ファイルの名前が分かった。
pub(super) fn file_known(desk: &mut Desk<'_>, call: OpenCall, kind: Option<String>, file: String) -> Move {
    if let Err(code) = wave_kind(kind.as_deref(), &file)? {
        desk.mci.used = true;
        return Ok(Step::Done(settled(Err(code))));
    }
    if without_wait(call.flags) & OPEN_ALIAS == 0 {
        alias_known(desk, call, file, None)
    } else {
        Ok(Step::Ask(MciAsk::Text { at: call.alias, chars: call.chars }, Next::Alias(call, file)))
    }
}

/// 別名が分かった。名前が使われていなければ、ファイルを開き始める。
pub(super) fn alias_known(desk: &Desk<'_>, call: OpenCall, file: String, alias: Option<String>) -> Move {
    let explicit = alias.is_some();
    let name = match alias {
        Some(alias) => alias,
        None => file.clone(),
    };
    if let Some(code) = taken(&*desk.waves, &name, explicit) {
        return Ok(Step::Done(Answer::new(code.word())));
    }
    Ok(wave::open(file, name, After::Number { at: call.answer }))
}

/// A 版か W 版の構造体の命令の型。
macro_rules! send_command {
    ($(#[$doc:meta])* $name:ident, $chars:expr) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = Args;
            type State<'a> = Desk<'a>;
            type Ask = MciAsk;
            type Next = Next;

            fn start(state: Desk<'_>, args: Args) -> Move {
                send(state, $chars, args)
            }

            fn resume(state: Desk<'_>, next: Next, reply: MciReply) -> Move {
                resumed(state, next, reply)
            }
        }
    };
}

send_command!(
    /// `mciSendCommandA`。
    SendCommandA,
    Chars::Ansi
);
send_command!(
    /// `mciSendCommandW`。
    SendCommandW,
    Chars::Wide
);
