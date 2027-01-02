//! ファイルの層の答えと旗を、呼び出しの形にする。

use sake_num::{Absent, OrAbsent as _};
use sake_linux_core::userns::{Global, Ids, View};
use sake_files::{Ownership, From, Refusal, Status};
use crate::end::{Case, state};
use crate::errno::Errno;
use crate::mman::Failure;
use super::{AT_CURRENT, STATUS};

/// 旗のビットの示す状態の旗。
///
/// # 契約
/// - 後: 知っている旗の全て @test(files_match_linux)
pub(in crate::calls) fn status(flags: u32) -> Status {
    Status::from_bits(flags, &STATUS)
}

/// 断る理由の番号。
pub(in crate::calls) const fn refused(refusal: Refusal) -> Errno {
    match refusal {
        Refusal::NotPermitted => Errno::NotPermitted,
        Refusal::NoEntry => Errno::NoEntry,
        // (制御端末が無いのも `ENXIO`)
        Refusal::NothingThere | Refusal::NoControllingTerminal => Errno::NothingThere,
        Refusal::BadDescriptor => Errno::BadDescriptor,
        Refusal::Denied => Errno::Access,
        Refusal::Exists => Errno::Exists,
        Refusal::NotDirectory => Errno::NotDirectory,
        Refusal::IsDirectory => Errno::IsDirectory,
        Refusal::Invalid => Errno::Invalid,
        Refusal::TooManyOpen => Errno::TooManyOpen,
        Refusal::NotSeekable => Errno::NotSeekable,
        Refusal::NoReader => Errno::NoReader,
        Refusal::WouldBlock => Errno::Again,
        Refusal::TooManyLinks => Errno::TooManyLinks,
        Refusal::NotEmpty => Errno::NotEmpty,
        Refusal::TooLong => Errno::TooLong,
        Refusal::IllegalSequence => Errno::IllegalSequence,
        Refusal::Busy => Errno::Busy,
        Refusal::ReadOnly => Errno::ReadOnly,
        Refusal::CrossDevice => Errno::CrossDevice,
        Refusal::NotSupported => Errno::NotSupported,
        Refusal::NoData => Errno::NoData,
        Refusal::Overflow => Errno::Overflow,
        Refusal::NoSpace => Errno::NoSpace,
        Refusal::Io => Errno::Io,
        Refusal::Running => Errno::Running,
        Refusal::NoDevice => Errno::NoDevice,
        Refusal::MessageTooLong => Errno::MessageTooLong,
        Refusal::NotConnected => Errno::NotConnected,
        Refusal::NotSocket => Errno::NotSocket,
        Refusal::ConnectionRefused => Errno::ConnectionRefused,
        Refusal::TimedOut => Errno::TimedOut,
        Refusal::HostUnreachable => Errno::HostUnreachable,
        Refusal::ConnectionReset => Errno::ConnectionReset,
        Refusal::AddressInUse => Errno::AddressInUse,
        Refusal::AddressNotAvailable => Errno::AddressNotAvailable,
        Refusal::NetworkUnreachable => Errno::NetworkUnreachable,
        Refusal::InProgress => Errno::InProgress,
        Refusal::AlreadyInProgress => Errno::AlreadyInProgress,
        Refusal::ConnectionAborted => Errno::ConnectionAborted,
        Refusal::NoDestination => Errno::NoDestination,
        Refusal::AlreadyConnected => Errno::AlreadyConnected,
        Refusal::WrongType => Errno::WrongType,
        Refusal::FileTooLarge | Refusal::OverFileSizeLimit => Errno::TooLarge,
    }
}

/// ファイルの操作の失敗の、システムコールの失敗。
pub(in crate::calls) const fn failure(failure: sake_files::Failure) -> Failure {
    match failure {
        sake_files::Failure::Refused(refusal) => Failure::Errno(refused(refusal)),
        sake_files::Failure::Unmeasured(case) => Failure::Unsupported(Case::File(case)),
        // (`/proc/<番号>/fd` のリンクを通した、名前の無いものへの操作)
        sake_files::Failure::Unnamed(_) => Failure::Unsupported(Case::File(sake_files::Case::Processes)),
        sake_files::Failure::Broken(what) => Failure::End(state(what)),
    }
}

/// 名前をたどり始める所。
pub(in crate::calls) const fn start(from: u32) -> From {
    if from == AT_CURRENT { From::Current } else { From::Open(from.cast_signed()) }
}

/// 記述子の番号の答え。
pub(in crate::calls) fn shown(fd: i32) -> u64 {
    fd.cast_unsigned().into()
}

/// 値の無い答え。
pub(in crate::calls) fn done(answer: sake_files::Answer<()>) -> Result<u64, Failure> {
    answer.map(|()| 0).map_err(failure)
}

/// 持ち主とグループの引数。`-1` は変えない。`view` から見て対応の無い番号は、後で断る値にする。
pub(super) fn ownership(view: View, user: u32, group: u32) -> Ownership {
    let global = |ids: Ids, number: u32| (number != u32::MAX).then(|| ids.global(number).map(Global::number).absent(Absent::NotFound, Ownership::UNMAPPED));
    Ownership { user: global(view.users, user), group: global(view.groups, group) }
}

/// 16 ビットの識別の引数を、32 ビットに広げる。`-1` は `-1` のまま。
pub(super) const fn widened(id: u32) -> u32 {
    let id = id & 0xFFFF;
    if id == 0xFFFF { u32::MAX } else { id }
}
