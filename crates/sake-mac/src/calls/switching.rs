//! 利用者・グループ・プロセスの組を替えるシステムコールと、`ioctl`。切り替えの規則は [`sake_mac_core::identity`]。

use sake_core::host::{Clock, Console};
use sake_files::Shown;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::identity::{self, Change, Grouping};
use sake_process::input::Input;

use super::{Answer, DONE, NOT_TERMINAL, Service, Stop};
use crate::end::Case;

/// `ioctl` の `FIOCLEX` と `FIONCLEX`。
const SET_CLOSE_ON_EXEC: u64 = 0x2000_6601;
const CLEAR_CLOSE_ON_EXEC: u64 = 0x2000_6602;
/// 端末の設定を聞く ioctl の命令 (TIOCGETA)。`isatty` はこれで端末かどうかを知る。
const TERMINAL_ATTRIBUTES: u64 = 0x4048_7413;

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `setuid(2)`・`setgroups(2)`・`setpgid(2)`・`setgid(2)`。
    pub(super) fn switch(&self, number: u32, first: u32, second: u32) -> Answer {
        let identity = self.files.identity();
        let result = match number {
            23 => identity::become_number(Change { current: identity.user, asked: first }),
            181 => identity::become_number(Change { current: identity.group, asked: first }),
            82 => identity::grouped(Grouping { own: self.files.process().0, process: first, group: second }).ok_or(Stop::Unmeasured(Case::Command))?,
            // (特権の無いプロセスは、グループの並びを替えられない)
            _ => Err(identity::NOT_PERMITTED),
        };
        result.map(|()| DONE).map_err(Stop::Errno)
    }

    /// `ioctl(2)`: どの記述子も端末ではない。
    pub(super) fn control(&mut self, fd: i32, command: u64) -> Answer {
        match command {
            SET_CLOSE_ON_EXEC | CLEAR_CLOSE_ON_EXEC => Ok(self.files.set_close_on_exec(fd, command == SET_CLOSE_ON_EXEC).map(|()| DONE)?),
            _ => match (self.files.stat_open(fd)?, command) {
                (Shown::Node(_) | Shown::Pipe { .. } | Shown::Outside(_) | Shown::Socket { .. } | Shown::Anonymous | Shown::Ring { .. }, TERMINAL_ATTRIBUTES) => Err(Stop::Errno(NOT_TERMINAL)),
                (Shown::Node(_) | Shown::Pipe { .. } | Shown::Outside(_) | Shown::Socket { .. } | Shown::Anonymous | Shown::Ring { .. }, _) => Err(Stop::Unmeasured(Case::Command)),
            },
        }
    }
}
