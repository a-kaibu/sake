//! ファイル全体を読む頼み ([`ReadWhole`]) の運び方。読む間の続きと読んだ中身は、スレッドの状態が持つ ([`Reading`])。

use core::fmt::Debug;

use kome::ThreadId;
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winfiles::whole::{ReadWhole, Unread};

use super::{Arrived, Carried, Carry, Keep, Resume};
use crate::end::End;
use crate::win::api::At;
use crate::win::ctx::{Ctx, DllState};
use crate::win::kernel32::file::{Started, Unstarted, read_whole, whole_bytes};
use crate::win::leaf::{Finished, Loans};
use crate::win::{Answered, Env, Pending, Reply, Whole, Windows, state};

/// ファイルを読むのを待つスレッドの、続きと読んだ中身。
#[derive(Clone, Debug, Save)]
pub(in crate::win) struct Reading {
    /// 続き。
    resume: Resume,
    /// 読み終えていれば、中身か読めない訳。
    read: Option<Result<Vec<u8>, Unread>>,
}

impl<D: DllState> Carry<D> for ReadWhole {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D>, keep: Keep<N>) -> Result<Carried<Result<Vec<u8>, Unread>, N>, End> {
        let why = match read_whole(ctx, &self.path, self.writers)? {
            Ok(Started::Reading(io, file)) => {
                parked(ctx, keep.resume())?;
                return Ok(Carried::Later(Reply::Block(Pending::Whole { io, file, reader: Whole::Step, answer: None })));
            }
            Ok(Started::Missing) => Unread::Missing,
            Ok(Started::Empty) => Unread::Empty,
            Err(Unstarted::NoDirectory) => Unread::NoDirectory,
            Err(Unstarted::Unopenable) => Unread::Unopenable,
            Err(Unstarted::Shared) => Unread::Shared,
            Err(Unstarted::TooLarge) => Unread::TooLarge,
            Err(Unstarted::NoResources) => Unread::NoResources,
        };
        Ok(Carried::Now(Err(why), keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Result<Vec<u8>, Unread>, End> {
        Ok(arrived.whole()?.map(<[u8]>::to_vec))
    }
}

/// スレッド `thread` の頼んだファイルを読み終えた。ファイルを閉じて中身を覚える。関数の答えは、待ちが解けてから続きが決める。
pub(in crate::win) fn settled(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, Finished { file, outcome, data, .. }: Finished<'_>) -> Result<Answered, End> {
    let expected = win.core.files.length(file).ok_or(state("読んでいるファイルが表に無い"))?;
    let read = whole_bytes(outcome, expected, data)?.map(<[u8]>::to_vec).ok_or(Unread::Changed);
    win.core.files.finish_reading(file, expected, env.host);
    arrived(win, thread, read)
}

/// 呼んだスレッドの続き `resume` を、ファイルを待つ間覚える。
pub(super) fn parked<D: DllState>(ctx: &mut Ctx<'_, '_, D>, resume: Resume) -> Result<(), End> {
    let thread = ctx.thread();
    let entry = ctx.parts().1.threads.get_mut(&thread).ok_or(state("ファイルを待つスレッドの状態が無い"))?;
    entry.reading = Some(Reading { resume, read: None });
    Ok(())
}

/// スレッド `thread` の待つ中身か、読めない訳 `read` を覚える。関数の答えは、待ちが解けてから続きが決める。
pub(super) fn arrived(win: &mut Windows, thread: ThreadId, read: Result<Vec<u8>, Unread>) -> Result<Answered, End> {
    let reading = win.core.threads.get_mut(&thread).and_then(|entry| entry.reading.as_mut()).ok_or(state("読み込みの続きを持たないスレッド"))?;
    reading.read = Some(read);
    Ok(Answered { value: 0, error: WinError::SUCCESS })
}

/// `at` のスレッドの読み込みの待ちが解けた。覚えた中身で続きを進める。
pub(in crate::win) fn finished(loans: &mut Loans<'_>, (win, env): (&mut Windows, &mut Env<'_>), at: At) -> Result<Reply, End> {
    let reading = win.core.threads.get_mut(&at.thread).and_then(|entry| entry.reading.take());
    let Some(Reading { resume, read: Some(read) }) = reading else { return Err(state("読み終えていない読み込みの待ちが解けた")) };
    resume.run(loans, (win, env), at, Arrived::Whole(read.as_deref().map_err(|unread| *unread)))
}
