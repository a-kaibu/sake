//! ファイル全体を読む頼み ([`ReadWhole`]) の運び方。読む間の続きと読んだ中身は、スレッドの状態が持つ ([`Reading`])。

use core::fmt::Debug;

use kome::{IoOutcome, ThreadId};
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winfiles::whole::{ReadWhole, Store, Transfer, Unread};

use super::{Arrived, Carried, Carry, Keep, Resume};
use crate::end::End;
use crate::host::Payload;
use crate::svc::files::Length;
use crate::win::api::At;
use crate::win::ctx::{Ctx, DllState};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::file::{Started, Unstarted, issue, read_whole, whole_bytes, writing};
use crate::win::leaf::{Finished, Loans};
use crate::win::{Answered, Env, Outgoing, Pending, Reply, Whole, Windows, state};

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

/// ファイル全体を書いて閉じるのを出す。中身が空ならすぐ閉じる。
fn store<D: DllState, N: Save + Clone + Debug + 'static>(Store { file, data }: Store, ctx: &mut Ctx<'_, '_, D>, keep: Keep<N>) -> Result<Carried<Result<Vec<u8>, Unread>, N>, End> {
    let token = ctx.core().files.get(file).ok_or(state("書くファイルが表に無い"))?.token();
    if data.is_empty() {
        let (_, core, env) = ctx.parts();
        core.files.finish_reading(file, 0, env.host);
        return Ok(Carried::Now(Ok(Vec::new()), keep));
    }
    let transfer = writing(&mut ctx.base::<Kernel32>(), (file, token), 0, Payload::new(data))?;
    let Some(io) = issue(ctx, Outgoing::Storage(transfer), Some(file))? else { return Ok(Carried::Now(Err(Unread::NoResources), keep)) };
    parked(ctx, keep.resume())?;
    Ok(Carried::Later(Reply::Block(Pending::Whole { io, file, reader: Whole::Stored, answer: None })))
}

impl<D: DllState> Carry<D> for Transfer {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D>, keep: Keep<N>) -> Result<Carried<Result<Vec<u8>, Unread>, N>, End> {
        match self {
            Transfer::Read(read) => read.carry(ctx, keep),
            Transfer::Store(write) => store(write, ctx, keep),
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<Result<Vec<u8>, Unread>, End> {
        <ReadWhole as Carry<D>>::received(arrived)
    }
}

/// スレッド `thread` の頼んだ全体の書き込みが終端した。長さと時刻を合わせてファイルを閉じる。
pub(in crate::win) fn stored(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, Finished { file, outcome, .. }: Finished<'_>) -> Result<Answered, End> {
    let now = win.core.file_time(env);
    let written = match outcome {
        IoOutcome::Done { transferred } => {
            win.core.files.finish_writing(file, Length { len: transferred, now }, env.host);
            Ok(Vec::new())
        }
        IoOutcome::Failed { .. } | IoOutcome::Cancelled { .. } => {
            win.core.files.finish_reading(file, 0, env.host);
            Err(Unread::Changed)
        }
    };
    arrived(win, thread, written)
}

/// スレッド `thread` の頼んだファイルを読み終えた。ファイルを閉じて中身を覚える。関数の答えは、待ちが解けてから続きが決める。
pub(in crate::win) fn settled(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, Finished { file, outcome, data, .. }: Finished<'_>) -> Result<Answered, End> {
    let expected = win.core.files.length(file).ok_or(state("読んでいるファイルが表に無い"))?;
    let read = whole_bytes(outcome, expected, data)?.map(<[u8]>::to_vec).ok_or(Unread::Changed);
    win.core.files.finish_reading(file, expected, env.host);
    arrived(win, thread, read)
}

/// 呼んだスレッドの続き `resume` を、ファイルを待つ間覚える。
pub(in crate::win) fn parked<D: DllState>(ctx: &mut Ctx<'_, '_, D>, resume: Resume) -> Result<(), End> {
    let thread = ctx.thread();
    let entry = ctx.parts().1.threads.get_mut(&thread).ok_or(state("ファイルを待つスレッドの状態が無い"))?;
    entry.reading = Some(Reading { resume, read: None });
    Ok(())
}

/// スレッド `thread` の待つ中身か、読めない訳 `read` を覚える。関数の答えは、待ちが解けてから続きが決める。
pub(in crate::win) fn arrived(win: &mut Windows, thread: ThreadId, read: Result<Vec<u8>, Unread>) -> Result<Answered, End> {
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
