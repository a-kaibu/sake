//! 答えにならない終わりと、断りの errno。

use sake_files::{Failure, Refusal};
use sake_process::abort::Abort;

use super::{BAD_ADDRESS, NO_MEMORY};
use crate::end::{Case, End, state};
use crate::mman;
use crate::transfer::Unwritable;

/// 失敗の errno。
///
/// # 契約
/// - 後: macOS の番号 @test(every_call_answers_as_macos_did)
#[must_use]
#[flux_rs::spec(fn(Refusal) -> u8{v: 0 < v && v < 107})]
pub(super) const fn errno(refusal: Refusal) -> u8 {
    match refusal {
        Refusal::NotPermitted => 1,
        Refusal::NoEntry => 2,
        Refusal::TimedOut => 60,
        Refusal::HostUnreachable => 65,
        Refusal::Io => 5,
        Refusal::Running => 26,
        Refusal::NoDevice => 19,
        Refusal::FileTooLarge | Refusal::OverFileSizeLimit => 27,
        Refusal::NothingThere | Refusal::NoControllingTerminal => 6,
        Refusal::BadDescriptor => 9,
        Refusal::Denied => 13,
        Refusal::Busy => 16,
        Refusal::ReadOnly => 30,
        Refusal::CrossDevice => 18,
        Refusal::Exists => 17,
        Refusal::NotDirectory => 20,
        Refusal::IsDirectory => 21,
        Refusal::Invalid => 22,
        Refusal::TooManyOpen => 24,
        Refusal::NoSpace => 28,
        Refusal::NotSeekable => 29,
        Refusal::NoReader => 32,
        Refusal::MessageTooLong => 40,
        Refusal::NotConnected => 57,
        Refusal::NotSocket => 38,
        Refusal::ConnectionRefused => 61,
        Refusal::AlreadyConnected => 56,
        Refusal::AddressInUse => 48,
        Refusal::AddressNotAvailable => 49,
        Refusal::NetworkUnreachable => 51,
        Refusal::InProgress => 36,
        Refusal::AlreadyInProgress => 37,
        Refusal::ConnectionAborted => 53,
        Refusal::NoDestination => 39,
        Refusal::WrongType => 41,
        Refusal::ConnectionReset => 54,
        Refusal::WouldBlock => 35,
        Refusal::TooManyLinks => 62,
        Refusal::TooLong => 63,
        Refusal::IllegalSequence => 92,
        Refusal::NotEmpty => 66,
        Refusal::NotSupported => 45,
        // (macOS の、無い属性は ENOATTR)
        Refusal::NoData => 93,
        Refusal::Overflow => 84,
    }
}

/// 答えにならない終わり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stop {
    /// 標準入力か外との通信を待つ。
    Wait,
    /// 他のスレッドかプロセスが進むのを待つ。
    Blocked,
    /// この時刻 (起動からのナノ秒) まで待つ。
    Sleeping(u64),
    /// errno を返す。
    Errno(u8),
    /// 確かめていない使い方。
    Unmeasured(Case),
    /// 実行を止める。
    End(End),
}

impl From<Failure> for Stop {
    fn from(failure: Failure) -> Stop {
        match failure {
            Failure::Refused(refusal) => refusal.into(),
            Failure::Unmeasured(case) => Stop::Unmeasured(Case::Files(case)),
            // (`/proc` は Linux だけにある)
            Failure::Unnamed(_) => Stop::Unmeasured(Case::Files(sake_files::Case::Processes)),
            Failure::Broken(what) => Stop::End(state(what)),
        }
    }
}

impl From<mman::Failure> for Stop {
    fn from(failure: mman::Failure) -> Stop {
        match failure {
            mman::Failure::Refused(refusal) => refusal.into(),
            mman::Failure::NoMemory => Stop::Errno(NO_MEMORY),
            mman::Failure::Unmeasured(case) => Stop::Unmeasured(case),
            mman::Failure::End(end) => Stop::End(end),
        }
    }
}

impl From<Refusal> for Stop {
    fn from(refusal: Refusal) -> Stop {
        Stop::Errno(errno(refusal))
    }
}

impl From<Unwritable> for Stop {
    fn from(unwritable: Unwritable) -> Stop {
        match unwritable {
            Unwritable::BadDescriptor => Refusal::BadDescriptor.into(),
            Unwritable::BadAddress => Stop::Errno(BAD_ADDRESS),
            Unwritable::Unmeasured => Stop::Unmeasured(Case::Address),
        }
    }
}

impl From<Abort> for Stop {
    fn from(abort: Abort) -> Stop {
        Stop::End(End::from(abort))
    }
}

impl From<End> for Stop {
    fn from(end: End) -> Stop {
        Stop::End(end)
    }
}
