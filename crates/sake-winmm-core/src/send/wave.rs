//! WAVE の装置を開いて、再生の終わりを待つ。

use kome::ObjectId;
use sake_core::end::Broken;
use sake_winapi::step::{Answer, Halt, Step};

use sake_winfiles::whole::{ReadWhole, Unread, Writers};

use super::{After, Desk, Located, MciAsk, Move, Next, Talk, Then, finish, lowest_free, proceed, settled, string, write_number};
use crate::answer::Said;
use crate::code::Code;
use crate::command::{WaveCommand, refused};
use crate::effect::Effects;
use crate::mci::MciCase;
use crate::wave::clip::Clip;
use crate::wave::deck::{Deck, Media};
use crate::wave::decks::Waited;
use crate::wave::run::{self, Modes, Outcome};
use crate::wave::play::Travel;
use crate::words::{Order, Reach};

/// 装置を開くために、ファイルの名前 `file` を解く。
pub(super) const fn open(file: String, name: String, after: After) -> Step<MciAsk, Next> {
    Step::Ask(MciAsk::WaveFile(file), Next::Resolved { name, after })
}

/// 解いたファイルを読む。
pub(super) fn read(Located { path, full }: Located, name: String, after: After) -> Step<MciAsk, Next> {
    Step::Ask(MciAsk::Read(ReadWhole { path, writers: Writers::Allowed }), Next::Loading { name, full, after })
}

/// 装置を表に足す。
pub(super) fn install(desk: &mut Desk<'_>, name: String, media: Option<Media>) -> Result<u32, Halt> {
    let id = lowest_free(desk)?;
    desk.waves.insert(id, Deck::new(desk.thread, name, media));
    Ok(id)
}

/// 開けなかった装置の答え。命令の形は使うはずだった番号を書く。
fn refuse(desk: &mut Desk<'_>, after: &After, code: Code) -> Move {
    match after {
        After::Number { at } => {
            let id = lowest_free(desk)?;
            write_number(desk, *at, id)?;
            Ok(Step::Done(settled(Err(code))))
        }
        After::Text(talk) | After::Once { talk, .. } => Ok(Step::Done(talk.done(desk, Err(code))?)),
    }
}

/// WAVE のファイルを読んだ。装置を開いて、続けることをする。
pub(super) fn loaded(desk: &mut Desk<'_>, (name, full): (String, String), after: After, read: Result<Vec<u8>, Unread>) -> Move {
    let bytes = match read {
        Ok(bytes) => bytes,
        Err(Unread::Missing) => return refuse(desk, &after, Code::FileNotFound),
        Err(Unread::Empty | Unread::NoDirectory | Unread::Unopenable | Unread::Shared | Unread::TooLarge | Unread::NoResources | Unread::Changed) => {
            return Err(refused(MciCase::BrokenWaveFile));
        }
    };
    let clip = Clip::parse(&bytes).ok_or(refused(MciCase::BrokenWaveFile))?;
    if desk.no_output {
        return refuse(desk, &after, Code::NoWaveOutput);
    }
    let id = install(desk, name, Some(Media { full, clip }))?;
    match after {
        After::Number { at } => {
            write_number(desk, at, id)?;
            Ok(Step::Done(settled(Ok(()))))
        }
        After::Text(talk) => Ok(Step::Done(talk.answer(desk, &Said::Number(id))?)),
        After::Once { talk, order: Order::Play(reach), wait } => once(desk, talk, id, (reach, wait)),
        After::Once { talk, order, wait: _ } => {
            let mut effects = Effects::default();
            let then = string::device(desk, talk, id, &order, Modes::default(), &mut effects)?;
            run::close(desk.waves, id, desk.now, &mut effects)?;
            proceed(desk, effects, then)
        }
    }
}

/// 一度だけ鳴らすために開いた装置 `id` を鳴らす。
fn once(desk: &mut Desk<'_>, talk: Talk, id: u32, (reach, wait): (Reach, bool)) -> Move {
    if !wait {
        desk.waves.get_mut(id).ok_or(Halt::Broken(Broken::State("WAVE の装置が無い")))?.once = true;
    }
    talk.clear(desk)?;
    let mut effects = Effects::default();
    match run::run(desk.waves, id, WaveCommand::Play(reach), Modes::default(), desk.now, &mut effects)? {
        Outcome::Done(Ok(())) if wait => proceed(desk, effects, Then::Wait { id, then: Waited::Close(id) }),
        Outcome::Done(Ok(())) => proceed(desk, effects, Then::Answer(Answer::new(0))),
        Outcome::Done(Err(code)) => {
            run::close(desk.waves, id, desk.now, &mut effects)?;
            proceed(desk, effects, Then::Answer(Answer::new(code.word())))
        }
        Outcome::Value(_) => Err(Halt::Broken(Broken::State("play が値を答えた"))),
    }
}

/// 番号 `id` の装置の再生の終わりを待つ。鳴っていなければ、直ちに待った後の答え。
pub(super) fn wait(desk: &mut Desk<'_>, id: u32, then: Waited) -> Move {
    let deck = desk.waves.get(id).ok_or(Halt::Broken(Broken::State("WAVE の装置が無い")))?;
    if !matches!(deck.travel, Travel::Playing { .. }) {
        return after_wait(desk, then);
    }
    Ok(match deck.ended {
        Some(signal) => Step::Ask(MciAsk::Reset(signal), Next::Lowered { signal, then }),
        None => Step::Ask(MciAsk::NewSignal, Next::Signalled { id, then }),
    })
}

/// 印を作った。装置に覚えて待つ。
pub(super) fn signalled(desk: &mut Desk<'_>, id: u32, then: Waited, signal: ObjectId) -> Move {
    desk.waves.get_mut(id).ok_or(Halt::Broken(Broken::State("WAVE の装置が無い")))?.ended = Some(signal);
    Ok(Step::Ask(MciAsk::Wait(signal), Next::Woken(then)))
}

/// 再生の終わりを待った後の答え。
pub(super) fn after_wait(desk: &mut Desk<'_>, then: Waited) -> Move {
    match then {
        Waited::Answer => finish(desk, Then::Answer(settled(Ok(())))),
        Waited::Close(id) => {
            let mut effects = Effects::default();
            if desk.waves.open(id) {
                run::close(desk.waves, id, desk.now, &mut effects)?;
            }
            proceed(desk, effects, Then::Answer(Answer::new(0)))
        }
    }
}
