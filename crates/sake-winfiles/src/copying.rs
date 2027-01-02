//! 進みを知らせるファイルの写し (kernel32 の `CopyFileExA`・`CopyFileExW`)。規則は guest/copyex.golden。
//!
//! 進みの手続きがあれば、写し元と写し先を OVERLAPPED のハンドルで開き (手続きに渡す)、写し先を元の長さの 0 で
//! 埋めて作ってから最初の呼び出しをする。中身は最初の呼び出しの後で写し、続けて 1 MiB ごとに呼ぶ
//! (2 回目の呼び出しの時点で、写し先には全部の中身がある)。

mod advancing;
#[cfg(test)]
mod tests;

use sake_host::{FoldedPath, HostPath, Relocate, Relocation};
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::files::attributes::{self, Marks};
use sake_save::Save;
use sake_winapi::args::{Flags, Handle};
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Reporting, Returned};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::changing::rules::{Doing, permits};
use crate::files::{Access, Opening, Share, obstacle_error};
use crate::relocating::rules::{USER_MAPPED_FILE, copy_error, guarded};
use crate::relocating::{Relocating, length_before, length_of, read_pair, same_file};

/// `COPY_FILE_FAIL_IF_EXISTS`。
const FAIL_IF_EXISTS: u32 = 0x1;

/// 受け付けて、写しの結果を変えないと測った旗 (RESTARTABLE を含む)。
const TAKEN: u32 = FAIL_IF_EXISTS | 0x2 | 0x4 | 0x8 | 0x80 | 0x800 | 0x1000 | 0x2000 | 0x8000;

/// `ERROR_INVALID_PARAMETER` になると測った旗。
const REFUSED: u32 = 0x10 | 0x20 | 0x40 | 0x100 | 0x200 | 0x400 | 0x4000 | 0x8000_0000;

/// `CopyFileExA` と `CopyFileExW` の引数。
type CopyArgs = (Va, Va, Va, Va, Va, Flags);

/// 写しの関数の触る所。
pub trait Copying: Relocating {
    /// `path` を `opening` の開き方の OVERLAPPED のハンドルで開く。
    ///
    /// # Errors
    /// 開けないこと、ハンドルが尽きること。
    fn open_overlapped(&mut self, path: &HostPath, opening: Opening) -> Result<Handle, Halt>;

    /// `handle` がまだファイルを指していれば閉じる。
    ///
    /// # Errors
    /// 閉じる途中の失敗。
    fn close_file_handle(&mut self, handle: Handle) -> Result<(), Halt>;
}

/// 写しの進み。進みの手続きが戻るまで持ち越す。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 元の道筋。
    pub from: HostPath,
    /// 写し先の道筋。
    pub to: HostPath,
    /// 元の長さ。
    pub total: u64,
    /// 知らせた長さ。
    pub done: u64,
    /// 中身を写したか。
    pub written: bool,
    /// 進みの手続きと、渡すハンドル (手続きが無ければ無し)。
    pub progress: Option<Progress>,
    /// pbCancel (NULL なら 0)。
    pub cancel: u32,
    /// 前から写し先が在ったか。
    pub over: bool,
    /// 写す前の写し先の長さ (変化の通知のため)。
    pub before: Option<u64>,
    /// 写す前の元の印。
    pub source: Option<Marks>,
    /// 写す前の写し先の印。
    pub target: Option<Marks>,
}

/// 進みの手続きの呼び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Progress {
    /// 手続き。
    pub routine: u32,
    /// lpData。
    pub data: u32,
    /// 元を開いたハンドル。
    pub source: u32,
    /// 写し先を開いたハンドル。
    pub target: u32,
    /// `PROGRESS_QUIET` が返った。
    pub quiet: bool,
}

/// 写しの関数の一歩。
type Copied = Result<Step<Reporting, Job>, Halt>;

/// 最後のエラーを `error` にして FALSE を返す。
const fn failed(error: WinError) -> Copied {
    Ok(Step::Done(Answer::fail(error, 0)))
}

/// `path` を権利 `access` で開くときの開き方。共有 `strict` が他のハンドルとぶつかれば `relaxed` を試し、
/// それもぶつかれば最後のエラー。
fn opening(state: &mut dyn Copying, path: &FoldedPath, access: Access, strict: Share, relaxed: Share) -> Result<Opening, WinError> {
    let strict = Opening { access, share: strict, vanishes: false };
    let relaxed = Opening { access, share: relaxed, vanishes: false };
    if state.obstacle(path, strict).is_none() {
        return Ok(strict);
    }
    match state.obstacle(path, relaxed) {
        None => Ok(relaxed),
        Some(obstacle) => Err(obstacle_error(obstacle)),
    }
}

/// 写し先と元の開き方。元は読むために開き、他の読みと削除を許す。書くハンドルがあれば書きも許す。写し先は共有せずに
/// 開き、共有できる相手がいれば読み書きを許す (guest/copyex.golden の hold)。
fn openings(state: &mut dyn Copying, from: &FoldedPath, to: &FoldedPath) -> Result<(Opening, Opening), WinError> {
    let source = opening(state, from, Access::READ, Share { read: true, write: false, delete: true }, Share { read: true, write: true, delete: true });
    let target = opening(state, to, Access { read: true, ..Access::WRITE }, Share { read: false, write: false, delete: false }, Share { read: true, write: true, delete: false });
    Ok((source?, target?))
}

/// 写しを始める: 旗と名前を確かめ、写し先を作り、進みの手続きがあれば最初の呼び出しをする。
fn begun(state: &mut dyn Copying, chars: Encoding, (from, to, routine, data, cancel, flags): CopyArgs) -> Copied {
    if flags.0 & REFUSED != 0 {
        return failed(WinError::INVALID_PARAMETER);
    }
    if flags.0 & !TAKEN != 0 {
        return Err(Halt::Refused(Kernel32Case::CopyFlags.into()));
    }
    let fail = flags.0 & FAIL_IF_EXISTS != 0;
    let pair = match read_pair(state, chars, from, to)? {
        Ok(pair) => pair,
        Err(error) => return failed(error),
    };
    let (folded_from, folded_to) = (pair.from.folded(), pair.to.folded());
    if same_file(state, &pair.from, &pair.to)? {
        return failed(if fail { WinError::FILE_EXISTS } else { WinError::SHARING_VIOLATION });
    }
    let (source, target) = match openings(state, &folded_from, &folded_to) {
        Ok(openings) => openings,
        Err(error) => return failed(error),
    };
    let (marks, marked) = (state.remembered(&folded_from), state.remembered(&folded_to));
    if !fail && guarded(marked, attributes::READONLY | attributes::HIDDEN | attributes::SYSTEM) {
        return failed(WinError::ACCESS_DENIED);
    }
    if !fail && state.mapped(&folded_to).is_some() {
        return failed(USER_MAPPED_FILE);
    }
    let over = length_of(state, &pair.to).is_ok();
    let before = length_before(state, &pair.to)?;
    let elevated = state.elevated();
    if !permits(state.table(), elevated, &folded_from, Doing::Read) || !permits(state.table(), elevated, &folded_to, Doing::PutFile) {
        return Err(Halt::Refused(Kernel32Case::UnmeasuredSecurity.into()));
    }
    let total = match state.shift(&pair.from, &pair.to, Relocation { how: Relocate::Reserve, replace: !fail }) {
        Ok(total) => total,
        Err(error) => {
            return match copy_error(error) {
                Some(guest) => failed(guest),
                None => Err(Halt::Storage(error)),
            };
        }
    };
    state.table().replaced(&folded_to, total);
    let progress = if routine.get() == 0 {
        None
    } else {
        let source = state.open_overlapped(&pair.from, source)?;
        let target = state.open_overlapped(&pair.to, target)?;
        Some(Progress { routine: routine.get(), data: data.get(), source: source.0, target: target.0, quiet: false })
    };
    let job = Job { from: pair.from, to: pair.to, total, done: 0, written: false, progress, cancel: cancel.get(), over, before, source: marks, target: marked };
    match job.progress {
        Some(progress) => Ok(advancing::call(job, progress, 1, Some(WinError::SUCCESS))),
        None => advancing::advance(state, job, advancing::Verdict::Continue),
    }
}

/// `CopyFileExA` (`WIDE` が偽。名前は既定の ANSI コードページ) と `CopyFileExW` (名前は UTF-16)。
#[derive(Clone, Copy, Debug)]
pub struct CopyFileEx<const WIDE: bool>;

impl<const WIDE: bool> Operation for CopyFileEx<WIDE> {
    type State<'a> = &'a mut dyn Copying;
    type Args = CopyArgs;
    type Ask = Reporting;
    type Next = Job;

    fn start(state: Self::State<'_>, args: Self::Args) -> Copied {
        begun(state, if WIDE { Encoding::Wide } else { Encoding::Ansi }, args)
    }

    fn resume(state: Self::State<'_>, job: Job, reply: Returned) -> Copied {
        advancing::returned(state, job, reply.value)
    }
}
