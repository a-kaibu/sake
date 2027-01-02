//! ゲストとの境目で、プロセスとスレッドの番号を訳す。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::pidns::{Named, View};
use sake_linux_core::sched_attr::Reading;
use sake_linux_core::sched_policy::Query;
use sake_num::{Absent, OrAbsent as _};

use crate::calls::{SchedulerCall, Service};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;
use crate::run::scheduling::{IOPRIO_WHO_USER, PRIO_USER};

/// どのスレッドにも振らない番号 (番号は小さい方から順に振る)。
const NOBODY: u32 = i32::MAX.cast_unsigned();

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 始めの名前空間の番号 `global` を、呼んだスレッドの名前空間の番号で戻す値。見えないものは 0。
    pub(super) fn own_number(&self, global: u32) -> u64 {
        self.disk.pids.view(self.number).shown(global).number().into()
    }

    /// 呼んだスレッドの名前空間の番号の見え方。
    pub(super) fn pids(&self) -> View<'_> {
        self.disk.pids.view(self.number)
    }

    /// ゲストの渡した、0 と負が番号でない意味を持つ番号の訳。
    ///
    /// # 契約
    /// - 拒む: 呼んだスレッドの名前空間に無い番号なら ESRCH
    pub(super) fn named(&self, number: u32) -> Result<u32, Failure> {
        Ok(self.pids().global_or_special(Named::new(number)).ok_or(Errno::NoProcess)?)
    }

    /// ゲストの指す相手の番号の訳。呼んだスレッドの名前空間に無い番号は、どのスレッドも指さない [`NOBODY`] にする
    /// (相手を探すのは引数を確かめた後なので、ここでは断らない)。
    pub(super) fn target(&self, number: u32) -> u32 {
        self.pids().global_or_special(Named::new(number)).absent(Absent::NotFound, NOBODY)
    }

    /// 順番と CPU の呼び出し `wanted` の相手の番号を訳す。
    pub(super) fn aimed(&self, wanted: SchedulerCall) -> SchedulerCall {
        match wanted {
            SchedulerCall::Priority { which, who } => SchedulerCall::Priority { which, who: self.ranked(which, PRIO_USER, who) },
            SchedulerCall::SetPriority { which, who, value } => SchedulerCall::SetPriority { which, who: self.ranked(which, PRIO_USER, who), value },
            SchedulerCall::IoPriority { which, who } => SchedulerCall::IoPriority { which, who: self.ranked(which, IOPRIO_WHO_USER, who) },
            SchedulerCall::SetIoPriority { which, who, value } => SchedulerCall::SetIoPriority { which, who: self.ranked(which, IOPRIO_WHO_USER, who), value },
            SchedulerCall::Affinity { process, length, at } => SchedulerCall::Affinity { process: self.target(process), length, at },
            SchedulerCall::SetAffinity { process, length, at } => SchedulerCall::SetAffinity { process: self.target(process), length, at },
            SchedulerCall::Attributes(reading) => SchedulerCall::Attributes(Reading { process: self.target(reading.process), ..reading }),
            SchedulerCall::SetAttributes { process, at, flags } => SchedulerCall::SetAttributes { process: self.target(process), at, flags },
            // (上限と下限を問うときの一つ目は、番号でなく順番の決め方)
            SchedulerCall::Policy { query: query @ (Query::Highest | Query::Lowest), first, second, third } => SchedulerCall::Policy { query, first, second, third },
            SchedulerCall::Policy { query: query @ (Query::Parameter | Query::Scheduler | Query::SetParameter | Query::SetScheduler), first, second, third } => SchedulerCall::Policy { query, first: self.target(first), second, third },
            SchedulerCall::Yield => SchedulerCall::Yield,
        }
    }

    /// `setpriority` と `ioprio_set` の相手。利用者を指す `which` の番号はそのまま。
    fn ranked(&self, which: u32, users: u32, who: u32) -> u32 {
        if which == users { who } else { self.target(who) }
    }
}
