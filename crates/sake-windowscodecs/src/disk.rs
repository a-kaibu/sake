//! 書くだけに開いたファイルの流れへ書いた中身を、ホストへ書き終えるまで呼び出しを止める。
//!
//! 全て Windows 実機 (guest/wicfilew.golden) で測った。書いた中身は呼び出しが戻る前にディスクに現れ、ほかの開き手が読める。

use std::collections::VecDeque;

use kome::{IoId, IoOutcome};
use sake::end::End;
use sake::svc::files::FileKey;
use sake::win::api::{Dll, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::leaf::{Finished, Loans};
use sake::win::step::{self, Resume};
use sake::win::{Answered, Pending, Reply, Whole, state};
use sake_kernel32::output;
use sake_save::Save;

use crate::Windowscodecs;
use crate::cases::WindowscodecsCase;

/// ファイルの `at` から書く中身。書かずに捨てると流れとディスクが食い違うので、[`blocked`] へ渡す。
#[derive(Clone, Debug, Save)]
#[must_use]
pub(crate) struct Put {
    /// ファイル。
    pub(crate) file: FileKey,
    /// ファイルの中の位置。
    pub(crate) at: u64,
    /// 中身。
    pub(crate) bytes: Vec<u8>,
}

/// 出している書き込み。
#[derive(Clone, Copy, Debug, Save)]
struct Sent {
    /// ファイル。
    file: FileKey,
    /// ファイルの中の位置。
    at: u64,
    /// バイト数。
    len: u64,
}

/// 書き終えるのを待つ呼び出し。
#[derive(Clone, Debug, Save)]
pub(crate) struct Writing {
    /// 書き終えたら進める続き。
    resume: Resume,
    /// 続きへ渡すもの。
    blocks: Vec<Vec<u8>>,
    /// 出している書き込み。
    sent: Sent,
    /// まだ出していない書き込み。
    rest: VecDeque<Put>,
}

/// 書き込み `put` を出して、残りと続きを覚え、スレッドを止める。
fn send(ctx: &mut Ctx<'_, '_, Windowscodecs>, put: Put, rest: VecDeque<Put>, (resume, blocks): (Resume, Vec<Vec<u8>>)) -> Result<Reply, End> {
    let api = resume.api();
    let len: u64 = sake_num::Clamped::clamped(put.bytes.len());
    let sent = Sent { file: put.file, at: put.at, len };
    let Some(io) = output::write_output_at(ctx, put.file, put.at, put.bytes)? else { return Err(unsupported(api, WindowscodecsCase::FileNotWritten)) };
    ctx.dll_mut().writes.insert(io, Writing { resume, blocks, sent, rest });
    Ok(Reply::Block(Pending::Whole { io, file: put.file, reader: Whole::Leaf(Dll::Windowscodecs), answer: None }))
}

/// 書き込み `puts` を順に終えてから、続き `resume` を `blocks` で進める。`puts` は空でない。
///
/// # 契約
/// - 拒む: 空の `puts`、要求を出せないとき
/// - 後: 一つ目を出してスレッドを止める @test(sake::guests wicfilew::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 要求を出した後で止まる
pub(crate) fn blocked(ctx: &mut Ctx<'_, '_, Windowscodecs>, puts: Vec<Put>, resume: Resume, blocks: Vec<Vec<u8>>) -> Result<Reply, End> {
    let mut rest = VecDeque::from(puts);
    let put = rest.pop_front().ok_or(state("書くものが無い書き込みの待ち"))?;
    send(ctx, put, rest, (resume, blocks))
}

/// 書き込みが終端した。長さと書いた時刻を伝える。
///
/// # 契約
/// - 拒む: 覚えていない要求は `End`。失敗か取消の終端と短い書き込みは `FileNotWritten`
/// - 後: ファイルの長さが書いた所まで伸びる @test(sake::guests wicfilew::the_default_host_matches_windows)
pub(crate) fn settled(ctx: &mut Ctx<'_, '_, Windowscodecs>, Finished { io, outcome, .. }: Finished<'_>) -> Result<Answered, End> {
    let writing = ctx.dll().writes.get(&io).ok_or(state("覚えていないファイルの書き込み"))?;
    let (api, sent) = (writing.resume.api(), writing.sent);
    if outcome != (IoOutcome::Done { transferred: sent.len }) {
        return Err(unsupported(api, WindowscodecsCase::FileNotWritten));
    }
    output::wrote_output(ctx, sent.file, sake::win::geom::Span { start: sent.at, len: sent.len });
    Ok(Answered { value: 0, error: WinError::SUCCESS })
}

/// 書き込みの待ちが解けた。残りがあれば次を出し、無ければ続きを進める。書き込みの要求でなければ `None`。
///
/// # 契約
/// - 拒む: 続きの拒むもの
/// - 後: 上の通り @test(sake::guests wicfilew::the_default_host_matches_windows)
/// - 失敗: 変えうる loans, process — 次の要求を出した後で止まる
pub(crate) fn resumed(loans: &mut Loans<'_>, process: (&mut sake::win::Windows, &mut sake::win::Env<'_>), at: sake::win::api::At, io: IoId) -> Result<Option<Reply>, End> {
    let writing = {
        let mut ctx: Ctx<'_, '_, Windowscodecs> = sake::win::leaf::enter(loans, (&mut *process.0, &mut *process.1), at)?;
        let Some(mut writing) = ctx.dll_mut().writes.remove(&io) else { return Ok(None) };
        if let Some(put) = writing.rest.pop_front() {
            return send(&mut ctx, put, writing.rest, (writing.resume, writing.blocks)).map(Some);
        }
        writing
    };
    step::arrived(writing.resume, loans, process, at, &writing.blocks).map(Some)
}
