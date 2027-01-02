//! `/proc/<番号>/comm` に書いて、スレッドの名前を変える。

use sake_files::Links;
use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;

use super::{Failure, Renaming, Service};
use crate::errno::Errno;
use crate::input::Input;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 呼んだプロセスが、番号 `number` のスレッドの名前を変えられるか。
    ///
    /// # 契約
    /// - 拒む: 居ない番号なら ESRCH、他のプロセスのスレッドなら EINVAL
    pub(super) fn may_rename(&mut self, number: u32) -> Result<(), Failure> {
        if number == self.number || self.stands(format!("/proc/self/task/{number}").as_bytes()) {
            return Ok(());
        }
        let shown = self.stands(format!("/proc/{number}").as_bytes());
        Err(if shown { Errno::Invalid } else { Errno::NoProcess }.into())
    }

    /// 番号 `number` のスレッドの名前を `text` にする。呼んだスレッドでないものは、呼び出しの後に全てのスレッドを持つ側が変える。
    pub(super) fn rename_thread(&mut self, number: u32, text: &[u8]) {
        if number == self.number {
            self.thread.rename(text);
        } else {
            self.renamed.clone_from(&Some(Renaming { thread: number, name: text.to_vec() }));
        }
    }

    /// 名前 `path` があるか。
    fn stands(&mut self, path: &[u8]) -> bool {
        self.disk.files.stat(sake_files::Path::here(path), Links::Keep).is_ok()
    }
}
