//! 連結の時間切れ: 受け付けで直前の要求の見張りにし、時刻が来ればその要求を取り消す。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::uring::{Cancellation, Completion, Guard, Guarding, Instants, Operation, Schedule, Timebase, Verdict, Watch};

use super::chain::Link;
use super::perform::negative;
use super::polling::dropped;
use super::state::{Instance, Window};
use crate::calls::Service;
use crate::disk::Disk;
use crate::end::End;
use crate::errno::Errno;
use crate::input::Input;

/// 受け付けた要求 `link` を鎖 `links` に足す。連結の時間切れは、直前の要求の見張りにする。受け付けに失敗すれば真。
///
/// # 契約
/// - 拒む: 直前の要求が無いか、見張りなら EINVAL
/// - 後: 見張りは単独で鎖に残らない @test(uring::rings_guard_requests_with_link_timeouts_like_linux)
pub(super) fn join(links: &mut Vec<Link>, mut link: Link) -> bool {
    if let (Verdict::Perform { operation: Operation::LinkTimeout(request), user_data, quiet, .. }, Some(schedule)) = (link.verdict, link.fetched.schedule) {
        if let Some(head) = links.last_mut()
            && head.guard.takes_guard()
        {
            head.guard = Guarding::Guarded(Guard { user_data, schedule, clock: request.clock, quiet });
            return false;
        }
        link.verdict = Verdict::Refused(Completion { user_data, result: negative(Errno::Invalid), flags: 0, chain: None, hidden: false });
    }
    let refused = matches!(link.verdict, Verdict::Refused(_));
    links.push(link);
    refused
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// `head` の値の要求の見張りが、時刻を測り始める。
    pub(super) fn ring_watched(&mut self, guard: Guard, head: u64) -> Watch {
        let schedule = self.ring_host(guard.schedule, guard.clock);
        Guard { schedule, ..guard }.armed(head, self.instants())
    }
}

impl Instance {
    /// 時刻の来た時間切れと見張りを、過ぎてからの長い順に終える。見張りが要求を取り消せば真。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 見張りの答えを置いてから、取り消した要求の答えを置いた @test(uring::rings_guard_requests_with_link_timeouts_like_linux)
    pub(super) fn expire<R: Region, S: Store>(&mut self, (window, disk): (&mut Window<'_, '_, R>, &mut Disk<S>), now: Instants) -> Result<bool, End> {
        let mut fired = false;
        while let Some((floor, chain)) = self.overdue_watch(now) {
            self.expire_timers(window, now, floor)?;
            // (先に終わった時間切れが、見張る要求なら、見張りはもう無い)
            let Some(watch) = self.chains.get_mut(&chain).and_then(|chain| chain.watch.take()) else { continue };
            fired = true;
            let canceled = self.cancel_watched(disk, window.number, watch.head())?;
            let found = if canceled.is_some() { Cancellation::Found } else { Cancellation::Missing };
            self.publish(window, &[watch.fired(found)], canceled.as_slice())?;
            self.flush_posts(window)?;
        }
        self.expire_timers(window, now, 0)?;
        Ok(fired)
    }

    /// `user_data` の値の、待っている要求か時間切れを一つ取り消し、その答えを返す。
    fn cancel_watched<S: Store>(&mut self, disk: &mut Disk<S>, number: u64, user_data: u64) -> Result<Option<Completion>, End> {
        let Some(poll) = self.polls.take(|poll| poll.user_data == user_data) else { return Ok(self.timers.cancel(Some(user_data))) };
        self.woken.push(poll.thread);
        let (answer, held) = dropped(disk, number, &poll);
        if let Some(description) = held {
            disk.files.unhold(description).map_err(crate::run::broken)?;
        }
        Ok(Some(answer))
    }

    /// 時刻の来た見張りのうち、一番過ぎたものの、過ぎた長さと鎖の番号。
    fn overdue_watch(&self, now: Instants) -> Option<(u64, u64)> {
        self.chains.iter().filter_map(|(&number, chain)| chain.watch.and_then(|watch| watch.overdue(now)).map(|overdue| (overdue, number))).max_by_key(|&(overdue, _)| overdue)
    }

    /// 一番早い時間切れか見張りの時刻が来るまでの長さ。
    pub(super) fn soonest(&self, now: Instants) -> Option<u64> {
        let watches = self.chains.values().filter_map(|chain| chain.watch.map(|watch| watch.remaining(now)));
        self.timers.soonest(now).into_iter().chain(watches).min()
    }

    /// `user_data` の値の見張り。
    fn watch_of(&mut self, user_data: u64) -> Option<&mut Watch> {
        self.chains.values_mut().filter_map(|chain| chain.watch.as_mut()).find(|watch| watch.user_data() == user_data)
    }

    /// `user_data` の値の見張りの時計。
    pub(super) fn watch_clock(&mut self, user_data: u64) -> Option<Timebase> {
        self.watch_of(user_data).map(|watch| watch.clock())
    }

    /// `user_data` の値の見張りの時刻を付け直す。無ければ偽。
    pub(super) fn rearm_watch(&mut self, user_data: u64, schedule: Schedule, now: Instants) -> bool {
        let Some(watch) = self.watch_of(user_data) else { return false };
        watch.rearm(schedule, now);
        true
    }
}
