//! 利用者・グループ・プロセスの組を替えるシステムコール。規則は [`sake_mac_core::identity`]。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::identity::{self, Change, Grouping};
use sake_process::input::Input;

use super::{Answer, DONE, Service, Stop};
use crate::end::Case;

/// `setuid(2)` と `setgid(2)`。
pub(super) fn become_number(current: Current, asked: Asked) -> Answer {
    let change = Change { current: current.0, asked: asked.0 };
    identity::become_number(change).map(|()| DONE).map_err(Stop::Errno)
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `setpgid(2)`。
    pub(super) fn set_group(&self, process: Asked, group: Group) -> Answer {
        let grouping = Grouping { own: self.files.process().0, process: process.0, group: group.0 };
        match identity::grouped(grouping) {
            Some(answer) => answer.map(|()| DONE).map_err(Stop::Errno),
            None => Err(Stop::Unmeasured(Case::Command)),
        }
    }
}

/// 今の番号。
#[derive(Clone, Copy)]
pub(super) struct Current(pub u32);
/// 求める番号。
#[derive(Clone, Copy)]
pub(super) struct Asked(pub u32);
/// 移し先の組。
#[derive(Clone, Copy)]
pub(super) struct Group(pub u32);
