//! プロセスを指す記述子を開く。

use sake_files::store::Store;
use sake_files::{Failure, Refusal, Status};

use crate::disk::Disk;
use crate::end::{End, state};
use crate::errno::Errno;
use crate::machine::Machine;
use crate::run::table::{Slot, Task};
use super::{Processes, failure};

impl<M: Machine> Processes<M> {
    /// pidfd_open(2)。`task` は表から外れている呼んだスレッド。
    ///
    /// # 契約
    /// - 拒む: 番号のプロセスが無ければ ESRCH、スレッドの番号 (長でない) なら EINVAL、記述子が空いていなければ EMFILE
    /// - 後: 指すプロセスが終わると読める記述子。実行の外のプロセス (番号 1 と始めの親) は終わらない @test(processes_behave_like_linux)
    pub(super) fn open_process<S: Store>(&self, task: &Task<M::Cpu>, disk: &mut Disk<S>, (process, nonblocking): (u32, bool)) -> Result<u64, End> {
        let own = task.process.number();
        if process != own {
            let found = self.owner(task, process);
            if found.is_some_and(|leader| leader != process) {
                return Ok(failure(Errno::Invalid));
            }
            if found.is_none() && process != 1 && process != self.outer.process {
                return Ok(failure(Errno::NoProcess));
            }
        }
        let ended = matches!(self.tasks.get(process), Some(Slot::Zombie(_)));
        let status = if nonblocking { Status::default().with(Status::NONBLOCK) } else { Status::default() };
        match disk.files.process_open(process, ended, status) {
            Ok(fd) => Ok(fd.cast_unsigned().into()),
            Err(Failure::Refused(Refusal::TooManyOpen)) => Ok(failure(Errno::TooManyOpen)),
            Err(_) => Err(state("pidfd を開けない")),
        }
    }
}
