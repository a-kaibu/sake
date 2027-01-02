//! 文字列の命令 (`mciSendStringA`・`W`)。読み方と行き先は [`crate::route`]。

use sake_core::end::Broken;
use sake_winapi::encoding::Encoding;
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Va;
use sake_winapi::args::DataLength;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{After, Desk, MciAsk, MciReply, Move, Next, Talk, Then, proceed, resumed, settled, wave};
use crate::answer::{Reading, Said, status_answer, truth};
use crate::code::Code;
use crate::command::{WaveCommand, refused};
use crate::effect::Effects;
use crate::mci::{MciCase, WAVEAUDIO};
use crate::route::{Devices, Route, route};
use crate::table::{taken, wave_kind};
use crate::wave::decks::Waited;
use crate::wave::run::{self, Modes, Outcome};
use crate::words::{Line, Opening, Order};

const CAPABILITY_TYPE: u32 = 4;

/// 呼び出しの引数。
type Args = (Va, Va, DataLength, Hwnd);

/// 文字列の命令を始める。
const fn send(chars: Encoding, (command, at, size, callback): Args) -> Move {
    let talk = Talk { chars, at, size: size.0, silent: false };
    Ok(Step::Ask(MciAsk::Text { at: command.get(), chars }, Next::Command { talk, callback }))
}

/// 命令の文字列が分かった。
pub(super) fn commanded(desk: &mut Desk<'_>, talk: Talk, callback: Hwnd, text: &str) -> Move {
    let devices = Devices { waves: &*desk.waves, movie_open: desk.movies.any_open(), thread: desk.thread };
    match route(devices, Line::read(text))? {
        Route::Reject(code) => Ok(Step::Done(talk.reject(desk, code)?)),
        Route::Open { name, opening } => open_text(desk, talk, name, opening),
        Route::CloseAll(ids) => close_all(desk, talk, &ids),
        Route::Device { id, opened_itself, order, wait, notify } => {
            let mut effects = Effects::default();
            let modes = Modes { notify: notify.then_some(callback), wait };
            let then = device(desk, Talk { silent: opened_itself, ..talk }, id, &order, modes, &mut effects)?;
            proceed(desk, effects, then)
        }
        Route::AutoOpen { name, order, wait } => Ok(wave::open(name.clone(), name, After::Once { talk: Talk { silent: true, ..talk }, order, wait })),
        Route::Miss => miss(desk, talk),
    }
}

/// `close all`。
fn close_all(desk: &mut Desk<'_>, talk: Talk, ids: &[u32]) -> Move {
    if ids.is_empty() {
        talk.clear(desk)?;
        return Ok(Step::Done(Answer::new(0)));
    }
    let mut effects = Effects::default();
    for id in ids {
        run::close(desk.waves, *id, desk.now, &mut effects)?;
    }
    let answer = talk.done(desk, Ok(()))?;
    proceed(desk, effects, Then::Answer(answer))
}

/// 開いていない別名への命令。初めてのものだけが最後のエラーを 0 にする。
fn miss(desk: &mut Desk<'_>, talk: Talk) -> Move {
    talk.clear(desk)?;
    let answer = if core::mem::replace(&mut desk.mci.missed, true) {
        Answer::new(Code::InvalidDeviceName.word())
    } else {
        settled(Err(Code::InvalidDeviceName))
    };
    Ok(Step::Done(answer))
}

/// `open` の命令。
fn open_text(desk: &mut Desk<'_>, talk: Talk, file: String, Opening { kind, alias }: Opening) -> Move {
    let explicit = alias.is_some();
    let name = alias.absent(Absent::Omitted, file.clone());
    if let Some(code) = taken(&*desk.waves, &name, explicit) {
        return Ok(Step::Done(talk.reject(desk, code)?));
    }
    if kind.is_none() && file.eq_ignore_ascii_case(WAVEAUDIO) {
        let id = wave::install(desk, name, None)?;
        return Ok(Step::Done(talk.answer(desk, &Said::Number(id))?));
    }
    if let Err(code) = wave_kind(kind.as_deref(), &file)? {
        return Ok(Step::Done(talk.done(desk, Err(code))?));
    }
    Ok(wave::open(file, name, After::Text(talk)))
}

/// 開いている装置 `id` への文字列の命令。する事を `effects` に足して、その後にすることを返す。
pub(super) fn device(desk: &mut Desk<'_>, talk: Talk, id: u32, order: &Order, modes: Modes, effects: &mut Effects) -> Result<Then, Halt> {
    let command = match order {
        Order::Play(reach) => WaveCommand::Play(*reach),
        Order::Stop => WaveCommand::Stop,
        Order::Pause => WaveCommand::Pause,
        Order::Resume => WaveCommand::Resume,
        Order::Seek(goal) => WaveCommand::Seek(*goal),
        Order::SetUnit(unit) => WaveCommand::SetUnit(*unit),
        Order::Close => WaveCommand::Close,
        Order::Status(item, track) => WaveCommand::Status(*item, *track),
        Order::Capability(item) => {
            let value = crate::wave::status::capability(*item).ok_or(refused(MciCase::UnmeasuredMciWord))?;
            return Ok(Then::Answer(talk.answer(desk, &Said::Word(if *item == CAPABILITY_TYPE { WAVEAUDIO } else { truth(value) }))?));
        }
        Order::Product => return Ok(Then::Answer(talk.answer(desk, &Said::Product)?)),
        Order::File => {
            let full = desk.waves.file(id).ok_or(refused(MciCase::EmptyWaveDevice))?;
            return Ok(Then::Answer(talk.answer(desk, &Said::File(full))?));
        }
        Order::Open(_) => return Err(Halt::Broken(Broken::State("open が開いた装置へ届いた"))),
    };
    let answer = match run::run(desk.waves, id, command, modes, desk.now, effects)? {
        Outcome::Done(Ok(())) if modes.wait && matches!(command, WaveCommand::Play(_)) => {
            talk.clear(desk)?;
            return Ok(Then::Wait { id, then: Waited::Answer });
        }
        Outcome::Done(result) => talk.done(desk, result)?,
        Outcome::Value(value) => {
            let Order::Status(item, _) = order else { return Err(Halt::Broken(Broken::State("値を答えない命令が値を答えた"))) };
            let said = status_answer(desk.waves.unit(id), Reading { item: *item, value });
            talk.answer(desk, &said)?
        }
    };
    Ok(Then::Answer(answer))
}

/// A 版か W 版の文字列の命令の型。
macro_rules! send_string {
    ($(#[$doc:meta])* $name:ident, $chars:expr) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = Args;
            type State<'a> = Desk<'a>;
            type Ask = MciAsk;
            type Next = Next;

            fn start(_: Desk<'_>, args: Args) -> Move {
                send($chars, args)
            }

            fn resume(mut state: Desk<'_>, next: Next, reply: MciReply) -> Move {
                resumed(&mut state, next, reply)
            }
        }
    };
}

send_string!(
    /// `mciSendStringA`。
    SendStringA,
    Encoding::Ansi
);
send_string!(
    /// `mciSendStringW`。
    SendStringW,
    Encoding::Wide
);
