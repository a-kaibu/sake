//! 順番の前後で、映す所とファイルの内容を揃える。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;

use crate::disk::Disk;
use crate::end::End;
use crate::input::Input;
use crate::machine::Machine;
use crate::mman::Opened;

use super::Processes;
use super::options::{Memories, Options, Progress};

impl<M: Machine> Processes<M> {
    /// io_uring の終わった要求の答えを置いてから [`Processes::turn`] を行い、呼び出しが映す所へ書いた分と、ファイルの変更を揃える。
    ///
    /// # 契約
    /// - 後: 映す所はファイルの今の内容を見せ、映す所へ書いた分はファイルにある @test(processes_behave_like_linux)
    pub(super) fn synced<H: Clock + Console + Control, I: Input, S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, host: &mut H, input: &mut I, disk: &mut Disk<S>, options: Options) -> Result<Progress, End> {
        // (io_uring が書いたファイルは、次の命令より先に映す所へ反映する)
        if self.settle_rings(memories, host, input, disk)? {
            self.pages.sync(memories, &mut disk.files, Opened::Kept)?;
        }
        let progress = self.turn(memories, host, input, disk, options)?;
        self.pages.sync(memories, &mut disk.files, Opened::Kept)?;
        self.pages.release(memories, &mut disk.files)?;
        Ok(progress)
    }
}
