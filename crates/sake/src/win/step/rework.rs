//! ゲストの開いたファイルの全体への頼み ([`Rework`]) の運び方。続きと中身は [`super::whole::Reading`] が持つ。

use core::fmt::Debug;

use kome::IoOutcome;
use sake_save::Save;
use sake_winfiles::rework::{Act, Doing, Rework, Reworking};
use sake_winfiles::whole::{Transfer as WholeTransfer, Unread};

use super::{Arrived, Carried, Carry, Keep, whole};
use crate::end::End;
use crate::host::{FoldedPath, Payload, Transfer};
use crate::svc::files::{FileKey, Length};
use crate::win::api::At;
use crate::win::ctx::{Ctx, DllState};
use crate::win::kernel32::file::{issue, whole_bytes, writing};
use crate::win::kernel32::mapping::shell::held;
use crate::win::kernel32::stat::file_time;
use crate::win::kernel32::{Kernel32, notify};
use crate::win::leaf::Finished;
use crate::win::{Answered, Env, Outgoing, Pending, Reply, Whole, Windows, state};

impl<D: DllState> Reworking for Ctx<'_, '_, D> {
    fn overlapped(&self, file: FileKey) -> bool {
        self.core().asyncs.contains_key(&file)
    }

    fn mapped(&self, path: &FoldedPath) -> bool {
        held(self, path).is_some()
    }
}

impl<D: DllState> Carry<D> for Rework {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D>, keep: Keep<N>) -> Result<Carried<Result<Vec<u8>, Unread>, N>, End> {
        let Rework { file, act } = self;
        let open = ctx.core().files.get(file).ok_or(state("働きかけるファイルが表に無い"))?;
        let token = open.token();
        let length = ctx.core().files.length(file).ok_or(state("開いたファイルの長さが無い"))?;
        let (transfer, doing) = match act {
            Act::Read => {
                let Ok(len) = u32::try_from(length) else { return Ok(Carried::Now(Err(Unread::TooLarge), keep)) };
                if len == 0 {
                    return Ok(Carried::Now(Err(Unread::Empty), keep));
                }
                (Transfer::Read { file: token, offset: 0, len }, Doing::Reading)
            }
            Act::Write(bytes) => {
                let Ok(len) = u32::try_from(bytes.len()) else { return Ok(Carried::Now(Err(Unread::TooLarge), keep)) };
                (writing(&mut ctx.base::<Kernel32>(), (file, token), 0, Payload::new(bytes))?, Doing::Writing(len))
            }
            Act::Resize(len) => (Transfer::Resize { file: token, len: u64::from(len) }, Doing::Resizing(len)),
        };
        let Some(io) = issue(ctx, Outgoing::Storage(transfer), Some(file))? else { return Ok(Carried::Now(Err(Unread::NoResources), keep)) };
        whole::parked(ctx, keep.resume())?;
        Ok(Carried::Later(Reply::Block(Pending::Whole { io, file, reader: Whole::Opened(doing), answer: None })))
    }

    fn received(arrived: Arrived<'_>) -> Result<Result<Vec<u8>, Unread>, End> {
        <WholeTransfer as Carry<D>>::received(arrived)
    }
}

/// スレッド `at` の頼んだ `doing` が終端した。ファイルの長さと位置を合わせ、読んだ中身を覚える。
pub(in crate::win) fn settled(win: &mut Windows, env: &mut Env<'_>, at: At, doing: Doing, Finished { file, outcome, data, .. }: Finished<'_>) -> Result<Answered, End> {
    let expected = win.core.files.length(file).ok_or(state("働きかけているファイルが表に無い"))?;
    let now = file_time(&mut Ctx::new(win, env, at));
    let read = match (doing, outcome) {
        (Doing::Reading, _) => {
            let read = whole_bytes(outcome, expected, data)?.map(<[u8]>::to_vec).ok_or(Unread::Changed);
            win.core.files.end(file, 0, None, env.host);
            read
        }
        (Doing::Writing(length), IoOutcome::Done { transferred }) => {
            // 書いた中身はファイルの先頭から始まる。
            win.core.files.seek(file, 0);
            win.core.files.end(file, transferred, Some(now), env.host);
            if transferred == u64::from(length) { Ok(Vec::new()) } else { Err(Unread::Changed) }
        }
        (Doing::Resizing(length), IoOutcome::Done { .. }) => {
            let written = win.core.files.resize(file, Length { len: u64::from(length), now });
            notify::written(&mut win.core, env, written)?;
            win.core.files.end(file, 0, None, env.host);
            Ok(Vec::new())
        }
        (Doing::Writing(_) | Doing::Resizing(_), IoOutcome::Failed { .. } | IoOutcome::Cancelled { .. }) => {
            win.core.files.end(file, 0, None, env.host);
            Err(Unread::Changed)
        }
    };
    whole::arrived(win, at.thread, read)
}
