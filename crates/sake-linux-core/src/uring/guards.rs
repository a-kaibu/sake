//! 連結の時間切れ (`IORING_OP_LINK_TIMEOUT`): 直前の要求を、時刻が来れば取り消す見張り。ほかの時間切れと違い、
//! 取り消しの要求 (`TIMEOUT_REMOVE`・`ASYNC_CANCEL`) には見つからず、数で終わる時間切れや `enter` の待ちを起こさない。

use super::completion::Completion;
use super::schedule::Schedule;
use super::timers::{Instants, Timebase};
use crate::errno::Errno;

/// 受け付けて、直前の要求が待つことになるのを待っている見張り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Guard {
    /// 見張りの答えに付ける値。
    pub user_data: u64,
    /// 時刻。
    pub schedule: Schedule,
    /// 要求の指した時計。
    pub clock: Timebase,
    /// 見張りの答えを置かない (`IOSQE_CQE_SKIP_SUCCESS`。時間切れと取り消しの答えは失敗の扱いでないので置かない)。
    pub quiet: bool,
}

/// 要求の見張りの有無。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guarding {
    /// 見張りは無い。
    Bare,
    /// 見張られる。
    Guarded(Guard),
    /// この要求自体が、付く先の無い見張り (受け付けの誤り)。
    Stray,
}

impl Guarding {
    /// 次の要求が見張りなら、これに付けられるか。見張りの後ろの見張りは付けられない。
    ///
    /// # 契約
    /// - 後: 見張りが無いときだけ真 @test(sake-linux-core uring::tests::guarding::a_guard_follows_only_a_bare_request)
    #[must_use]
    pub const fn takes_guard(self) -> bool {
        matches!(self, Guarding::Bare)
    }
}

/// 取り消しで、見張る要求が見つかったか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cancellation {
    /// 取り消した。
    Found,
    /// 無かった。
    Missing,
}

/// 時刻を待っている見張り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Watch {
    guard: Guard,
    head: u64,
    absolute: bool,
    deadline: u64,
}

const fn answer(guard: Guard, errno: Errno) -> Completion {
    Completion { user_data: guard.user_data, result: errno.number().cast_signed().wrapping_neg(), flags: 0, chain: None, hidden: guard.quiet }
}

impl Guard {
    /// `head` の値の要求が待つことになった。時刻を測り始める。
    ///
    /// # 契約
    /// - 後: 長さは `now` から数える @test(sake-linux-core uring::tests::guarding::a_watch_counts_down_and_answers_as_linux_does)
    #[must_use]
    pub const fn armed(self, head: u64, now: Instants) -> Watch {
        let (absolute, deadline) = self.schedule.deadline(now);
        Watch { guard: self, head, absolute, deadline }
    }

    /// 見張る要求が、先に (または同時に) 終わったときの答え (ECANCELED)。
    ///
    /// # 契約
    /// - 後: `quiet` なら置かない答え @test(sake-linux-core uring::tests::guarding::a_watch_counts_down_and_answers_as_linux_does)
    #[must_use]
    pub const fn dismissed(self) -> Completion {
        answer(self, Errno::Canceled)
    }
}

impl Watch {
    /// 見張りの `user_data`。
    #[must_use]
    pub const fn user_data(self) -> u64 {
        self.guard.user_data
    }

    /// 取り消す要求の `user_data`。
    #[must_use]
    pub const fn head(self) -> u64 {
        self.head
    }

    /// 要求の指した時計。
    #[must_use]
    pub const fn clock(self) -> Timebase {
        self.guard.clock
    }

    /// 見張る要求が先に終わったときの答え ([`Guard::dismissed`])。
    #[must_use]
    pub const fn dismissed(self) -> Completion {
        self.guard.dismissed()
    }

    /// 時刻が来ていれば、過ぎてからの長さ。
    ///
    /// # 契約
    /// - 後: 来ていなければ `None` @test(sake-linux-core uring::tests::guarding::a_watch_counts_down_and_answers_as_linux_does)
    #[must_use]
    pub const fn overdue(self, now: Instants) -> Option<u64> {
        now.of(self.reading()).checked_sub(self.deadline)
    }

    /// 時刻が来るまでの長さ。過ぎていれば 0。
    #[must_use]
    pub const fn remaining(self, now: Instants) -> u64 {
        self.deadline.saturating_sub(now.of(self.reading()))
    }

    /// `deadline` を比べる時計。長さで待つものは、壁時計が変わっても変わらない。
    const fn reading(self) -> Timebase {
        if self.absolute { self.guard.clock } else { Timebase::Monotonic }
    }

    /// 時刻を付け直す (`IORING_LINK_TIMEOUT_UPDATE`)。
    ///
    /// # 契約
    /// - 後: 新しい時刻で待つ @test(sake-linux-core uring::tests::guarding::a_watch_counts_down_and_answers_as_linux_does)
    pub const fn rearm(&mut self, schedule: Schedule, now: Instants) {
        (self.absolute, self.deadline) = schedule.deadline(now);
    }

    /// 時刻が来て、見張る要求を取り消したときの、見張りの答え。見つかれば ETIME、無ければ ENOENT。
    ///
    /// # 契約
    /// - 後: 取り消した要求の答えより先に置く答え @test(sake-linux-core uring::tests::guarding::a_watch_counts_down_and_answers_as_linux_does)
    #[must_use]
    pub const fn fired(self, cancellation: Cancellation) -> Completion {
        match cancellation {
            Cancellation::Found => answer(self.guard, Errno::Expired),
            Cancellation::Missing => answer(self.guard, Errno::NoEntry),
        }
    }
}
