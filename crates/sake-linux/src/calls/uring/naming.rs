//! ゲストのメモリを受け付けで読む要求 (`名前を持つ要求の名前、`epoll_ctl` の事象): 行うときは読んだものを使う。

use sake_core::host::{Clock, Console, Control};
use sake_files::Watch;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::epoll::Event;
use sake_linux_core::uring::{admits_destination, Completion, NameChange, Operation, Schedule, Verdict};

use super::perform::{Performed, negative};
use crate::calls::{Failure, Name, Service};
use crate::end::{Case, state};
use crate::errno::Errno;
use crate::input::Input;

/// 受け付けで読んでおくもの。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Fetched {
    /// 時間切れの時刻と付け直す時刻。
    pub(super) schedule: Option<Schedule>,
    /// 名前を持つ要求の名前。
    pub(super) name: Option<Vec<u8>>,
    /// 二つの名前を持つ要求の、行き先の名前。
    pub(super) second: Option<Vec<u8>>,
    /// `epoll_ctl` の事象。消す操作には無い。
    pub(super) event: Option<Event>,
}

/// `AT_EMPTY_PATH`。
const EMPTY_PATH: u32 = 0x1000;

/// 空の名前を受け付けるか (`getname_flags` の `LOOKUP_EMPTY`)。
#[derive(Clone, Copy)]
enum Empty {
    Allowed,
    Refused,
}

impl Empty {
    const fn of(flags: u32) -> Empty {
        if flags & EMPTY_PATH == 0 { Empty::Refused } else { Empty::Allowed }
    }
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 受け付けで名前を読む。空の名前は、受け付けない要求なら ENOENT。
    fn ring_name(&mut self, address: u64, empty: Empty) -> Result<Vec<u8>, Failure> {
        let name = self.name_at(address)?;
        match empty {
            Empty::Refused if name.is_empty() => Err(Errno::NoEntry.into()),
            Empty::Allowed | Empty::Refused => Ok(name),
        }
    }

    /// 名前を変える操作の名前を、Linux の読む順に読む。
    fn ring_both(&mut self, change: NameChange) -> Result<(Vec<u8>, Option<Vec<u8>>), Failure> {
        let (first, empty, second) = match change {
            NameChange::Rename { from, to, .. } => (from.address, Empty::Refused, Some(to.address)),
            NameChange::Link { from, to, flags } => (from.address, Empty::of(flags), Some(to.address)),
            NameChange::Symlink { target, link } => (target, Empty::Refused, Some(link.address)),
            NameChange::Remove { at, .. } | NameChange::MakeDirectory { at, .. } => (at.address, Empty::Refused, None),
        };
        let first = self.ring_name(first, empty)?;
        let second = second.map(|address| self.ring_name(address, Empty::Refused)).transpose()?;
        Ok((first, second))
    }

    /// 読んだ名前で、名前を変える。
    fn ring_change(&mut self, change: NameChange, fetched: &Fetched) -> Result<u64, Failure> {
        let name = |read: &Option<Vec<u8>>| read.clone().map(Name::Copied).ok_or(state("名前が無い"));
        let first = name(&fetched.name)?;
        match change {
            NameChange::Rename { from, to, flags } => self.rename(from.directory.cast_unsigned(), first, to.directory.cast_unsigned(), name(&fetched.second)?, flags),
            NameChange::Link { from, to, flags } => self.link(from.directory.cast_unsigned(), first, to.directory.cast_unsigned(), name(&fetched.second)?, flags),
            NameChange::Symlink { link, .. } => self.make_link(first, link.directory.cast_unsigned(), name(&fetched.second)?),
            NameChange::Remove { at, flags } => self.remove(at.directory.cast_unsigned(), first, flags),
            NameChange::MakeDirectory { at, mode } => self.make_directory(at.directory.cast_unsigned(), first, mode),
        }
    }

    /// 要求の指す名前か事象を読む。読めなければ受け付けの失敗。
    ///
    /// # 契約
    /// - 拒む: 名前か事象に触れられなければ EFAULT、名前が長すぎれば ENAMETOOLONG
    /// - 後: 受け付けの時の内容 @test(uring::rings_open_and_stat_files_like_linux)
    pub(super) fn ring_fetched(&mut self, verdict: Verdict) -> Result<(Verdict, Fetched), Failure> {
        let mut fetched = Fetched::default();
        let Verdict::Perform { operation, user_data, .. } = verdict else { return Ok((verdict, fetched)) };
        let read = match operation {
            Operation::Open { address, into, flags, .. } => self.ring_name(address, Empty::Refused).and_then(|name| {
                fetched.name = Some(name);
                Ok(admits_destination(into, flags)?)
            }),
            Operation::Stat { address, flags, .. } => self.ring_name(address, Empty::of(flags)).map(|name| fetched.name = Some(name)),
            Operation::Names(change) => self.ring_both(change).map(|(first, second)| (fetched.name, fetched.second) = (Some(first), second)),
            Operation::EpollControl { operation, address, .. } => self.epoll_asked(operation, address).map(|event| fetched.event = event),
            Operation::Transfer { .. } | Operation::Timeout(_) | Operation::LinkTimeout(_) | Operation::TimeoutRemove { .. } | Operation::Message { .. } | Operation::Accept { .. } | Operation::Connect { .. } | Operation::Shutdown { .. } | Operation::Socket { .. } | Operation::Install { .. } | Operation::Sync { .. } | Operation::Close { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) => return Ok((verdict, fetched)),
        };
        match read {
            Ok(()) => Ok((verdict, fetched)),
            Err(Failure::Errno(refused)) => Ok((Verdict::Refused(Completion { user_data, result: negative(refused), flags: 0, chain: None, hidden: false }), fetched)),
            Err(other) => Err(other),
        }
    }

    /// `openat`・`statx`・`epoll_ctl`・名前を変える操作を、受け付けで読んだもので行う。
    ///
    /// # 契約
    /// - 拒む: 名前つきパイプの相手を待つ開き方は扱わない使い方
    /// - 後: 同じシステムコールの答え @test(uring::rings_open_and_stat_files_like_linux)
    pub(super) fn ring_with_fetched(&mut self, number: u64, operation: Operation, fetched: &Fetched) -> Result<Performed, Failure> {
        let name = || fetched.name.clone().map(Name::Copied).ok_or(state("名前が無い"));
        let done = match operation {
            Operation::Names(change) => self.ring_change(change, fetched),
            Operation::EpollControl { epoll, operation, descriptor, .. } => self.epoll_apply(Watch { epoll, fd: descriptor }, operation, fetched.event),
            Operation::Open { directory, flags, mode, into, .. } => {
                let name = name()?;
                self.ring_into(number, into, |service| service.open(directory.cast_unsigned(), name, flags, mode))
            }
            Operation::Stat { directory, flags, mask, answer, .. } => self.stat_extended(directory.cast_unsigned(), name()?, flags, mask, answer),
            Operation::Transfer { .. } | Operation::Timeout(_) | Operation::LinkTimeout(_) | Operation::TimeoutRemove { .. } | Operation::Message { .. } | Operation::Accept { .. } | Operation::Connect { .. } | Operation::Shutdown { .. } | Operation::Socket { .. } | Operation::Install { .. } | Operation::Sync { .. } | Operation::Close { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) => return Err(state("受け付けで読むものの無い操作").into()),
        };
        match done {
            Ok(value) => Ok(Performed::answered(i32::try_from(value).map_err(|_| state("開いた記述子"))?)),
            Err(Failure::Errno(refused)) => Ok(Performed::answered(negative(refused))),
            Err(Failure::Waits(_)) => Err(Failure::Unsupported(Case::RingOperation(18))),
            Err(other) => Err(other),
        }
    }
}
