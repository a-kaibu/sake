//! `ptrace` の読み書き: 権限の無いページにも届く (Linux の `FOLL_FORCE`)。

use kome::Access;
use sake_guestmem::region::Region;
use sake_process::areas::Kind;
use sake_process::space::{PAGE_BYTES, page_down};

use crate::end::End;
use super::{Allowed, ProcessMemory, granting};

impl<R: Region> ProcessMemory<'_, R> {
    /// `at` のページを一時的に読めるように (`write` なら書けるようにも) して、`act` を行う。届かない番地なら偽。
    ///
    /// # 契約
    /// - 拒む: kome の失敗と資源の上限なら `End`
    /// - 後: 区画の権限は変わらない。分け合う所へは、書ける区画にだけ書く @test(ptrace_behaves_like_linux)
    fn forced(&mut self, at: u64, write: bool, act: impl FnOnce(&mut Self) -> Result<bool, End>) -> Result<bool, End> {
        let page = page_down(at);
        let Some(area) = self.layout.areas.at_or_above(page).filter(|area| area.start <= page) else {
            // (スタックの下は、触れると伸びる)
            return if self.demand().touch(at, Access::Read)? { act(self) } else { Ok(false) };
        };
        if area.prot.allows(Access::Read) && (!write || area.prot.allows(Access::Write)) {
            return act(self);
        }
        match area.kind {
            Kind::Private | Kind::Unreserved | Kind::Stack | Kind::Object(_) | Kind::Kernel(_) => {}
            Kind::Shared(_) if !write => {}
            Kind::Shared(_) | Kind::Absent(_) | Kind::Shown(_) => return Ok(false),
        }
        let raised = granting(Allowed { read: true, write: write || area.prot.allows(Access::Write), execute: area.prot.allows(Access::Execute) });
        let whole = page..page.saturating_add(PAGE_BYTES);
        if !self.space.read(page, &mut [0])? {
            self.space.populate(page, &whole, raised)?;
        }
        if self.space.protect(&whole, raised)?.is_err() {
            return Ok(false);
        }
        let done = act(self);
        if self.space.protect(&whole, area.prot)?.is_err() {
            return Ok(false);
        }
        done
    }

    /// 追う側が `at` から `out` の長さを読む。全部は読めなければ偽。
    pub(crate) fn peek(&mut self, at: u64, out: &mut [u8]) -> Result<bool, End> {
        for (address, byte) in (at..).zip(out.iter_mut()) {
            let read = self.forced(address, false, |memory| Ok(memory.space.read(address, std::slice::from_mut(byte))? || memory.copy_in(address, std::slice::from_mut(byte))? == 1))?;
            if !read {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// 追う側が `at` から `data` を書く。全部は書けなければ偽。
    pub(crate) fn poke(&mut self, at: u64, data: &[u8]) -> Result<bool, End> {
        for (address, byte) in (at..).zip(data.iter()) {
            let wrote = self.forced(address, true, |memory| Ok(memory.copy_out(address, std::slice::from_ref(byte))? == 1))?;
            if !wrote {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
