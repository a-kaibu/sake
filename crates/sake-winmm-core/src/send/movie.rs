//! 動画の装置を開き、開いた装置への構造体の命令を行う。規則は Windows 実機 (guest/mcivideo.golden・mcistop.golden)。

use sake_host::{FoldedPath, HostPath};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Step};

use sake_winfiles::whole::{ReadWhole, Unread, Writers};

use super::{Desk, MciAsk, Move, Next, Then, lowest_free, proceed, settled, write_number};
use crate::code::Code;
use crate::command::{Message, movie::movie_command, refused};
use crate::effect::Effects;
use crate::mci::MciCase;
use crate::mciparams::{CAPABILITY, Field, Params, RECTANGLE, STATUS, address, size};
use crate::movie::Movie;
use crate::movie::device::Device;
use crate::movie::run::{self, Outcome, World};

/// 動画のファイルの名前を解いた。装置を開き始める。
pub(super) fn named(desk: &mut Desk<'_>, answer: Va, path: &HostPath) -> Move {
    if let Some(player) = &desk.movies.player {
        return if player.path == path.folded() { Ok(Step::Done(Answer::new(Code::DeviceOpen.word()))) } else { Err(refused(MciCase::SecondMovie)) };
    }
    let id = lowest_free(desk)?;
    desk.movies.reads.insert(desk.thread, id);
    Ok(Step::Ask(MciAsk::Read(ReadWhole { path: path.clone(), writers: Writers::Allowed }), Next::MovieLoading { id, path: path.folded(), answer }))
}

/// 動画のファイルを読んだ。
pub(super) fn loaded(desk: &mut Desk<'_>, (id, answer): (u32, Va), path: FoldedPath, read: Result<Vec<u8>, Unread>) -> Move {
    desk.movies.reads.remove(&desk.thread);
    let bytes = match read {
        Ok(bytes) => bytes,
        Err(Unread::Missing) => {
            write_number(desk, answer, id)?;
            desk.mci.used = true;
            return Ok(Step::Done(Answer::fail(WinError::SUCCESS, Code::FileNotFound.word())));
        }
        Err(Unread::Empty | Unread::NoDirectory | Unread::Unopenable | Unread::Shared | Unread::TooLarge | Unread::NoResources | Unread::Changed) => {
            return Err(refused(MciCase::UnopenableMovie));
        }
    };
    let Ok(movie) = Movie::open(&bytes) else { return Err(refused(MciCase::BrokenMovie)) };
    write_number(desk, answer, id)?;
    desk.movies.player = Some(Device::new(id, path, movie));
    let first = !core::mem::replace(&mut desk.mci.used, true);
    // x64 の Windows は最初の命令でも 0 を残す (guest/x64mcipause.golden)。
    let error = if first && !desk.wide { WinError::MOD_NOT_FOUND } else { WinError::SUCCESS };
    Ok(Step::Done(Answer::fail(error, 0)))
}

/// 構造体の欄 `index` に値を書く。番地の幅の欄は上の語を 0 にする。
pub(super) fn write_field(desk: &mut Desk<'_>, params: Params, (fields, index): (&[Field], usize), value: u32) -> Result<(), sake_winapi::step::Halt> {
    let at = address(params.width, params.at, fields, index);
    write_number(desk, at, value)?;
    let wide = fields.get(index).is_some_and(|field| size(params.width, *field) == 8);
    if wide { write_number(desk, Va::new(at.get().wrapping_add(4)), 0) } else { Ok(()) }
}

/// 開いている動画の装置への構造体の命令。
pub(super) fn command(desk: &mut Desk<'_>, params: Params, message: Message) -> Move {
    let command = match movie_command(&mut desk.guest, params, message)? {
        Ok(command) => command,
        Err(code) => return Ok(Step::Done(settled(Err(code)))),
    };
    let world = World { now: desk.now, audible: desk.audible };
    let mut effects = Effects::default();
    let succeeded = Then::Answer(settled(Ok(())));
    let then = match run::run(desk.movies, command, world, &mut effects)? {
        Outcome::Succeeded(error) => Then::Answer(Answer::fail(error, 0)),
        Outcome::Failed(code) => Then::Answer(settled(Err(code))),
        Outcome::Status(value) => {
            write_field(desk, params, (&STATUS, 1), value)?;
            succeeded
        }
        Outcome::Capability(value) => {
            write_field(desk, params, (&CAPABILITY, 1), value)?;
            succeeded
        }
        Outcome::Rectangle(area) => {
            for (index, value) in (1..).zip(area) {
                write_field(desk, params, (&RECTANGLE, index), value)?;
            }
            succeeded
        }
        Outcome::Show(target) => Then::Show(target),
        Outcome::Close(Some(stage)) => Then::Close(stage),
        Outcome::Close(None) => succeeded,
        Outcome::Aim(target) => Then::Aim(target),
    };
    proceed(desk, effects, then)
}
