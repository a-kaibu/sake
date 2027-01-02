//! `ptrace` の読み書き: 権限の無いページにも届く (Linux の `FOLL_FORCE`)。

use kome::Access;
use sake_guestmem::region::Region;
use sake_process::areas::Kind;
use sake_process::space::{PAGE_BYTES, page_down};

use sake_mem::guest::len64;
use crate::end::{End, state};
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
        // (内容を置いてあって読めないページは、そのまま権限を上げる)
        self.space.fill(&whole, raised)?;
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
        Ok(self.reach_read(at, out)? == out.len())
    }

    /// 追う側が `at` から `data` を書く。全部は書けなければ偽。
    pub(crate) fn poke(&mut self, at: u64, data: &[u8]) -> Result<bool, End> {
        Ok(self.reach_write(at, data)? == data.len())
    }

    /// `at` から `out` へ、権限の無いページからも読み、読めた長さを返す。届かないページで止まる。
    pub(crate) fn reach_read(&mut self, at: u64, out: &mut [u8]) -> Result<usize, End> {
        let mut done = 0;
        while done < out.len() {
            let from = at.wrapping_add(len64(done));
            let end = done.saturating_add(to_page_end(from, out.len().saturating_sub(done))?);
            let piece = out.get_mut(done..end).ok_or_else(|| state("読むページの長さ"))?;
            let length = piece.len();
            if !self.forced(from, false, |memory| Ok(memory.space.read(from, piece)? || memory.copy_in(from, piece)? == length))? {
                break;
            }
            done = end;
        }
        Ok(done)
    }

    /// `at` から `data` を、権限の無いページにも書き、書けた長さを返す。届かないページで止まる。
    pub(crate) fn reach_write(&mut self, at: u64, data: &[u8]) -> Result<usize, End> {
        let mut done = 0;
        while done < data.len() {
            let to = at.wrapping_add(len64(done));
            let end = done.saturating_add(to_page_end(to, data.len().saturating_sub(done))?);
            let piece = data.get(done..end).ok_or_else(|| state("書くページの長さ"))?;
            if !self.forced(to, true, |memory| Ok(memory.copy_out(to, piece)? == piece.len()))? {
                break;
            }
            done = end;
        }
        Ok(done)
    }
}

/// `at` から `left` バイトのうち、`at` のページに収まる長さ。
fn to_page_end(at: u64, left: usize) -> Result<usize, End> {
    let room = usize::try_from(PAGE_BYTES.saturating_sub(at % PAGE_BYTES)).map_err(|_| state("ページの残り"))?;
    Ok(room.min(left))
}
