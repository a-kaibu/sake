//! 記述子でなく登録した表の枠に開く要求と、枠を閉じる要求。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::uring::{Destination, OnExec};

use crate::calls::files::failure;
use crate::calls::{Failure, Service};
use crate::end::state;
use crate::errno::Errno;
use crate::input::Input;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// `make` の開くものを、`into` があれば記述子でなく表の枠に置く。枠に置くときは記述子の数の上限にかからない。
    ///
    /// # 契約
    /// - 拒む: `make` の失敗はそのまま。置けなければ [`Destination::without_table`] か [`sake_linux_core::uring::Registered::install`] の失敗で、開いたものは放す
    /// - 後: 枠に置いたなら、要求の答え @test(uring::rings_open_into_slots_like_linux)
    pub(super) fn ring_into(&mut self, number: u64, into: Option<Destination>, make: impl FnOnce(&mut Self) -> Result<u64, Failure>) -> Result<u64, Failure> {
        let Some(into) = into else { return make(self) };
        self.disk.files.divert();
        let made = make(self);
        let held = self.disk.files.claim().map_err(failure)?;
        made?;
        let held = held.ok_or(state("開いたものが無い"))?;
        let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
        let installed = match instance.files.as_mut() {
            Some(table) => table.install(into, held),
            None => Err(into.without_table()),
        };
        match installed {
            Ok(installed) => {
                if let Some(previous) = installed.previous {
                    self.disk.files.unhold(previous).map_err(failure)?;
                }
                Ok(installed.answer.into())
            }
            Err(refused) => {
                self.disk.files.unhold(held).map_err(failure)?;
                Err(refused.into())
            }
        }
    }

    /// 借りている記述子 `lent` の開いたものを指す、最も小さい番号の記述子を作る。
    ///
    /// # 契約
    /// - 拒む: 空いた番号が無ければ EMFILE
    /// - 後: 作った番号 @test(uring::rings_open_into_slots_like_linux)
    pub(super) fn ring_install_descriptor(&mut self, lent: i32, on_exec: OnExec) -> Result<u64, Failure> {
        let fd = self.disk.files.duplicate(lent, 0.., on_exec == OnExec::Close).map_err(failure)?;
        u64::try_from(fd).map_err(|_| state("作った記述子").into())
    }

    /// 枠 `slot` を閉じる。
    pub(super) fn ring_empty_slot(&mut self, number: u64, slot: u32) -> Result<(), Failure> {
        let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
        let table = instance.files.as_mut().ok_or(Errno::NothingThere)?;
        let held = table.remove(slot)?;
        self.disk.files.unhold(held).map_err(failure)?;
        Ok(())
    }
}
