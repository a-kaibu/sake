//! 名前の属性を変える処理 ([`sake_winfiles::marking`]) の触る所と、ハンドルから属性と時刻を変える ntdll の関数。
//!
//! sake の記憶域は属性を持たないので、変えた属性は実行の間だけ道筋ごとに覚え ([`crate::svc::files::Files::mark`])、
//! GetFileAttributesA・FindFirstFileA が答え、CreateFileA・DeleteFileA・RemoveDirectoryA・CopyFileA・MoveFileExA が
//! 読み取り専用・隠し・システムの印で拒む。どの立つ所が残るかは CI の Windows で測った (guest/fileattr.golden の attr.*・bit.*)。

use crate::guest::Va;
use crate::win::cases::Kernel32Case;
use crate::win::api::unsupported;
use crate::win::kernel32::look::Kind;
use crate::win::Reply;
use crate::end::End;
use crate::win::ctx::{Ctx, DllState};
use crate::host::{Create, FoldedPath, HostPath, OpenHow};
use crate::svc::attributes::Marks;
use crate::svc::watches::Kinds;
use crate::win::kernel32::look::marks_of_name;
use crate::win::kernel32::notify;
use crate::win::step::{Halt, stopped};
use sake_winfiles::marking::Marking;
use crate::win::kernel32::{Kernel32, needs};
use crate::win::kernel32::notify::refuse_watched;
use crate::win::kernel32::stat::file_time;
use sake_winfiles::info::wish;
use sake_winfiles::marking::{marks_of, remember};
use crate::svc::stamps::{Wish, Wishes};
use crate::win::abi::{self, Guest};
use crate::win::handles::{Handle, Object};
use crate::win::report::Report;
use crate::win::word::Word;
use crate::win::state;
use sake_cpu::exec::Access;

/// FILE_BASIC_INFORMATION の大きさ (作った・触れた・書いた・変えた時刻と属性、8 の揃え)。
const BASIC_SIZE: u32 = 40;
/// STATUS_INFO_LENGTH_MISMATCH。
const INFO_LENGTH_MISMATCH: u32 = 0xC000_0004;
/// STATUS_INVALID_HANDLE。
const BAD_HANDLE: u32 = 0xC000_0008;
/// STATUS_INVALID_PARAMETER。
const BAD_PARAMETER: u32 = 0xC000_000D;
/// STATUS_ACCESS_DENIED。
const DENIED: u32 = 0xC000_0022;
/// STATUS_ACCESS_VIOLATION。
const VIOLATION: u32 = 0xC000_0005;

/// ntdll の NtSetInformationFile の FileBasicInformation: ハンドルの指すファイルかディレクトリの時刻と属性を変える。
///
/// 時刻は 0 なら変えず、全てのビットが立てば動かさない。変えた時刻 (ChangeTime) は sake の関数のどれも返さないので持たない。
/// 属性は 0 なら変えない。
///
/// # 契約
/// - 拒む: ファイルでもディレクトリでもないハンドル (無いものを除く)、測っていない負の時刻、見張られているディレクトリの中の変化は `Unsupported`
/// - 後: 書けない `block` と読めない `info` は STATUS_ACCESS_VIOLATION、40 バイトより短ければ STATUS_INFO_LENGTH_MISMATCH、無いハンドルは STATUS_INVALID_HANDLE、属性と時刻を変えられないハンドルは STATUS_ACCESS_DENIED、ディレクトリへの TEMPORARY は STATUS_INVALID_PARAMETER。他は変えて `block` に STATUS_SUCCESS と 0 を書き、STATUS_SUCCESS を返す。最後のエラーは変えない @test(sake::guests ntbasic::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 時刻を変えた後で止まる
pub(in crate::win) fn nt_set_basic(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle, (block, info, length): (Va, Va, u32)) -> Result<Reply, End> {
    let report = Report::Status(block, needs::word(ctx));
    let size = if needs::word(ctx) == Word::Wide { 16 } else { 8 };
    if abi::probe(ctx.process(), ctx.env(), block, size, Access::Write).or_fault()?.is_err() {
        return Ok(Reply::Return(VIOLATION));
    }
    if length < BASIC_SIZE {
        return Ok(Reply::Return(INFO_LENGTH_MISMATCH));
    }
    let Ok(bytes) = abi::read_value::<[u8; 40]>(ctx.process(), ctx.env(), info).or_fault()? else { return Ok(Reply::Return(VIOLATION)) };
    let (path, kind, key, stampable) = match ctx.core().handles.get(handle) {
        Some(Object::File(key)) => {
            let open = ctx.core().files.get(key).ok_or(state("ハンドルの指すファイルが無い"))?;
            (open.path().clone(), Kind::File, key, open.stampable())
        }
        Some(Object::Directory(key)) => {
            let open = ctx.core().files.directory(key).ok_or(state("ハンドルの指すディレクトリが無い"))?;
            (open.path().clone(), Kind::Directory, key, open.stampable())
        }
        None => return Ok(Reply::Return(BAD_HANDLE)),
        Some(_) => return Err(unsupported(api, Kernel32Case::SetTimeOtherHandle)),
    };
    if !stampable {
        return Ok(Reply::Return(DENIED));
    }
    let [a0, a1, a2, a3, a4, a5, a6, a7, b0, b1, b2, b3, b4, b5, b6, b7, c0, c1, c2, c3, c4, c5, c6, c7, _, _, _, _, _, _, _, _, d0, d1, d2, d3, _, _, _, _] = bytes;
    let asked = [[a0, a1, a2, a3, a4, a5, a6, a7], [b0, b1, b2, b3, b4, b5, b6, b7], [c0, c1, c2, c3, c4, c5, c6, c7]];
    let mut times = [Wish::Leave; 3];
    for (wanted, time) in times.iter_mut().zip(asked) {
        *wanted = wish(u64::from_le_bytes(time)).map_err(|case| unsupported(api, case))?;
    }
    let bits = u32::from_le_bytes([d0, d1, d2, d3]);
    let marks = if bits == 0 {
        None
    } else {
        match marks_of(kind, bits) {
            Some(marks) => Some(marks),
            None => return Ok(Reply::Return(BAD_PARAMETER)),
        }
    };
    refuse_watched(ctx, api, Kernel32Case::SetTimeWatched)?;
    let now = file_time(ctx);
    let [created, accessed, written] = times;
    let wishes = Wishes { created, accessed, written };
    match kind {
        Kind::File => ctx.parts().1.files.set_times(key, wishes, now),
        Kind::Directory => ctx.parts().1.files.set_directory_times(key, wishes, now),
    }
    if let Some(marks) = marks {
        remember(ctx, &path, kind, marks).map_err(|halt| crate::win::step::ended(api, halt))?;
    }
    if let Some((at, done)) = report.written(0)
        && let Err(reply) = ctx.write_or_raise(at, &done)?
    {
        return Ok(reply);
    }
    Ok(Reply::Return(report.finished(0)))
}

/// 属性を変える関数の触る所。
#[must_use]
pub fn marking<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Marking {
    ctx
}

impl<D: DllState> Marking for Ctx<'_, '_, D> {
    fn remembered(&mut self, path: &FoldedPath) -> Option<Marks> {
        marks_of_name(&mut self.base(), path)
    }

    fn keep(&mut self, path: FoldedPath, marks: Marks) {
        self.parts().1.files.mark(path, marks);
    }

    fn adopt(&mut self, path: &HostPath) {
        let linked = self.env().host.identify(path).is_ok_and(|found| found.is_some_and(|identity| identity.links > 1));
        if !linked {
            return;
        }
        let folded = path.folded();
        let len = match self.core().files.known_length(&folded) {
            Some(len) => Ok(len),
            None => self.env().host.open(path, OpenHow { read: true, write: false, create: Create::Never, truncate: false }).map(|opened| {
                self.env().host.close(opened.file);
                opened.len
            }),
        };
        if let Ok(len) = len {
            let (_, core, env) = self.parts();
            core.files.linked_file(&folded, len, &mut *env.host);
        }
    }

    fn changed(&mut self, path: &FoldedPath, kinds: Kinds) -> Result<(), Halt> {
        let (_, core, env) = self.parts();
        notify::changed(core, env, path, kinds).map_err(stopped)
    }
}
