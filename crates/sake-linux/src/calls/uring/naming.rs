//! ゲストのメモリを受け付けで読む要求 (`openat`・`statx` の名前、`epoll_ctl` の事象): 行うときは読んだものを使う。

use sake_core::host::{Clock, Console, Control};
use sake_files::Watch;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::epoll::Event;
use sake_linux_core::uring::{Completion, Operation, Schedule, Verdict};

use super::perform::{Performed, negative};
use crate::calls::{Failure, Name, Service};
use crate::end::{Case, state};
use crate::input::Input;

/// 受け付けで読んでおくもの。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Fetched {
    /// 時間切れの時刻と付け直す時刻。
    pub(super) schedule: Option<Schedule>,
    /// 名前を持つ要求の名前。
    pub(super) name: Option<Vec<u8>>,
    /// `epoll_ctl` の事象。消す操作には無い。
    pub(super) event: Option<Event>,
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 要求の指す名前か事象を読む。読めなければ受け付けの失敗。
    ///
    /// # 契約
    /// - 拒む: 名前か事象に触れられなければ EFAULT、名前が長すぎれば ENAMETOOLONG
    /// - 後: 受け付けの時の内容 @test(uring::rings_open_and_stat_files_like_linux)
    pub(super) fn ring_fetched(&mut self, verdict: Verdict) -> Result<(Verdict, Fetched), Failure> {
        let mut fetched = Fetched::default();
        let Verdict::Perform { operation, user_data, .. } = verdict else { return Ok((verdict, fetched)) };
        let read = match operation {
            Operation::Open { address, .. } => self.name_at(address).map(|name| fetched.name = Some(name)),
            Operation::Stat { address, flags, .. } => self.name_or_empty(address, flags).map(|name| fetched.name = Some(name)),
            Operation::EpollControl { operation, address, .. } => self.epoll_asked(operation, address).map(|event| fetched.event = event),
            Operation::Transfer { .. } | Operation::Timeout(_) | Operation::LinkTimeout(_) | Operation::TimeoutRemove { .. } | Operation::Message { .. } | Operation::Accept { .. } | Operation::Connect { .. } | Operation::Shutdown { .. } | Operation::Sync { .. } | Operation::Close { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) => return Ok((verdict, fetched)),
        };
        match read {
            Ok(()) => Ok((verdict, fetched)),
            Err(Failure::Errno(refused)) => Ok((Verdict::Refused(Completion { user_data, result: negative(refused), flags: 0, chain: None, hidden: false }), fetched)),
            Err(other) => Err(other),
        }
    }

    /// `openat`・`statx`・`epoll_ctl` を、受け付けで読んだもので行う。
    ///
    /// # 契約
    /// - 拒む: 名前つきパイプの相手を待つ開き方は扱わない使い方
    /// - 後: 同じシステムコールの答え @test(uring::rings_open_and_stat_files_like_linux)
    pub(super) fn ring_with_fetched(&mut self, operation: Operation, fetched: &Fetched) -> Result<Performed, Failure> {
        let name = || fetched.name.clone().map(Name::Copied).ok_or(state("名前が無い"));
        let done = match operation {
            Operation::EpollControl { epoll, operation, descriptor, .. } => self.epoll_apply(Watch { epoll, fd: descriptor }, operation, fetched.event),
            Operation::Open { directory, flags, mode, .. } => self.open(directory.cast_unsigned(), name()?, flags, mode),
            Operation::Stat { directory, flags, mask, answer, .. } => self.stat_extended(directory.cast_unsigned(), name()?, flags, mask, answer),
            Operation::Transfer { .. } | Operation::Timeout(_) | Operation::LinkTimeout(_) | Operation::TimeoutRemove { .. } | Operation::Message { .. } | Operation::Accept { .. } | Operation::Connect { .. } | Operation::Shutdown { .. } | Operation::Sync { .. } | Operation::Close { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) => return Err(state("受け付けで読むものの無い操作").into()),
        };
        match done {
            Ok(value) => Ok(Performed::answered(i32::try_from(value).map_err(|_| state("開いた記述子"))?)),
            Err(Failure::Errno(refused)) => Ok(Performed::answered(negative(refused))),
            Err(Failure::Waits(_)) => Err(Failure::Unsupported(Case::RingOperation(18))),
            Err(other) => Err(other),
        }
    }
}
