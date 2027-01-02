//! 外す、権限と使い方の指示、大きさと場所の替え。

use super::Failure;
use core::ops::Range;
use sake_num::{Absent, OrAbsent as _};
use sake_linux_core::remap::{self, Advice, Asked, Bounds, Place, Remap, Stretch};
use kome::{Access, Prot};
use sake_guestmem::region::Region;
use sake_cpu::alu::low32;
use sake_process::abort::Abort;
use sake_process::areas::{Area, Kind, SharedObject};
use sake_process::space::{page_down, page_up};
use crate::end::Case;
use crate::errno::Errno;
use super::limited::{EVERYWHERE, held, is_data};
use super::{MACHINE_MEMORY, PROT_READ, PROT_WRITE, PROT_EXEC, PROT_SEM, PROT_GROWSDOWN, PROT_GROWSUP, ProcessMemory, no_memory};

use sake_linux_core::maps::{AnonName, Naming};

impl<R: Region> ProcessMemory<'_, R> {
    /// 端 `edges` のうち、使われている範囲の途中にあるものの数だけ範囲を増やしても、上限に収まるか。
    ///
    /// # 契約
    /// - 後: 切った後の数が上限以下なら真 @test(sake-linux mman::tests::the_number_of_areas_is_limited)
    pub(super) fn can_split(&self, edges: [u64; 2]) -> bool {
        let cuts = edges.into_iter().filter(|edge| self.layout.areas.at_or_above(*edge).is_some_and(|area| area.start < *edge)).count();
        cuts == 0 || self.layout.areas.count().saturating_add(cuts) <= self.layout.area_limit
    }

    /// `start` から `end` までを空ける。
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> Result<(), Failure>)]
    pub(super) fn remove(&mut self, start: u64, end: u64) -> Result<(), Failure> {
        // 途中を抜く (両端が同じ範囲の中) ときだけ、範囲の数が増える。
        let hole = self.layout.areas.at_or_above(start).is_some_and(|area| area.start < start && end < area.end);
        if hole && self.layout.areas.count() >= self.layout.area_limit {
            return Err(Errno::NoMemory.into());
        }
        self.layout.largest = self.layout.largest.max(self.mapped_bytes());
        self.layout.most = self.layout.most.max(self.resident()?);
        self.space.unmap(&(start..end))?.map_err(no_memory)?;
        self.layout.note_removal(&(start..end));
        self.layout.areas.remove(&(start..end));
        self.layout.backings.clear(&(start..end));
        self.layout.unmapped();
        Ok(())
    }

    /// munmap(2)。
    ///
    /// # 契約
    /// - 拒む: `at` がページの境でない、範囲が利用者の番地を超える、長さが 0 なら EINVAL
    /// - 後: 範囲には何も対応していない。初めから何も無くてもよい @test(memory_calls_match_linux)
    /// - 失敗: 変えうる self — 途中で資源が尽きる @test(memory_calls_match_linux)
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> Result<u64, Failure>)]
    pub(crate) fn unmap(&mut self, at: u64, len: u64) -> Result<u64, Failure> {
        let (start, limit) = (self.layout.abi.untagged(at), self.layout.abi.task_end());
        if page_down(start) != start || start > limit || len > limit.wrapping_sub(start) || len == 0 {
            return Err(Errno::Invalid.into());
        }
        self.remove(start, start.saturating_add(page_up(len)))?;
        Ok(0)
    }

    /// mprotect(2)。
    ///
    /// # 契約
    /// - 拒む: `at` がページの境でないか知らない権限なら EINVAL、範囲に対応の無い所があるか、機械のメモリより多くを書けるようにすれば ENOMEM、伸びる端までの変更なら扱わない使い方
    /// - 後: 範囲の権限は `rights` のもの @test(memory_calls_match_linux)
    /// - 失敗: 変えうる self — 断る所の前までは変わっている (Linux と同じ) @test(memory_calls_match_linux)
    #[flux_rs::spec(fn(&mut Self, u64, u64, u64) -> Result<u64, Failure>)]
    pub(crate) fn protect(&mut self, at: u64, len: u64, rights: u64) -> Result<u64, Failure> {
        let bits = low32(rights);
        let growing = bits & (PROT_GROWSDOWN | PROT_GROWSUP);
        if growing == PROT_GROWSDOWN | PROT_GROWSUP {
            return Err(Errno::Invalid.into());
        }
        let start = self.layout.abi.untagged(at);
        if page_down(start) != start {
            return Err(Errno::Invalid.into());
        }
        if len == 0 {
            return Ok(0);
        }
        // 長さをページへ切り上げると 64 ビットを溢れる範囲は、権限を見る前に断られる。
        let Some(end) = start.checked_add(page_up(len)).filter(|_| len <= page_down(u64::MAX)) else { return Err(Errno::NoMemory.into()) };
        let bits = bits & !growing;
        if u64::from(low32(rights)) != rights || bits & !(PROT_READ | PROT_WRITE | PROT_EXEC | PROT_SEM) != 0 {
            return Err(Errno::Invalid.into());
        }
        if growing != 0 {
            return Err(Failure::Unsupported(Case::GrowingProtection));
        }
        if !self.can_split([start, end]) {
            return Err(Errno::NoMemory.into());
        }
        let prot = self.asked(bits);
        // 一つの範囲の、新しく書けるようにする部分が機械のメモリより多ければ、その前で止まる。
        let too_large = self.layout.areas.as_slice().iter().find(|area| {
            let part = area.end.min(end).saturating_sub(area.start.max(start));
            area.kind == Kind::Private && prot.allows(Access::Write) && !area.prot.allows(Access::Write) && part > MACHINE_MEMORY
        });
        let reach = too_large.map(|area| area.start.max(start)).absent(Absent::NotFound, end);
        // 書けるようになってデータに数える量が上限を超える範囲は、その前で止まる。
        let mut data = held(&self.layout.areas, &EVERYWHERE, is_data);
        let over = self.layout.areas.as_slice().iter().find(|area| {
            let part = area.end.min(end).saturating_sub(area.start.max(start));
            if part == 0 || is_data(area) || !is_data(&Area { prot, ..**area }) {
                return false;
            }
            data = data.saturating_add(part);
            !self.layout.memory_limit.holds_data(data)
        });
        let reach = reach.min(over.map(|area| area.start.max(start)).absent(Absent::NotFound, end));
        // 読むだけで対応づけた共有メモリとファイルは、書けるようにできない (EACCES)。
        let sealed = [self.layout.read_only_attachment(&(start..end), prot), self.layout.read_only_view(&(start..end), prot)].into_iter().flatten().min();
        let range = start..reach.min(sealed.absent(Absent::NotFound, end));
        self.layout.note_protection(&range, prot);
        let covered = self.layout.areas.protect(&range, prot);
        if covered > start {
            self.space.protect(&(start..covered), prot)?.map_err(|resource| Failure::from(Abort::Limit(resource)))?;
            self.guard_views(&(start..covered))?;
        }
        if sealed == Some(covered) {
            return Err(Errno::Access.into());
        }
        if covered < end { Err(Errno::NoMemory.into()) } else { Ok(0) }
    }

    /// madvise(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない番号と境でない番地は EINVAL、root だけの番号は EPERM、対応の無い所があれば (他の所には効いた後で) ENOMEM、無名の自分だけでない所への `MADV_FREE` は EINVAL
    /// - 後: `MADV_DONTNEED` の無名の自分だけの所は、次に読めば 0 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self — 断る所の前までは捨てている (Linux と同じ)
    pub(crate) fn advise_memory(&mut self, at: u64, len: u64, number: u32) -> Result<u64, Failure> {
        let advice = remap::advice(number)?;
        let range = remap::advised(Stretch { at: self.layout.abi.untagged(at), length: len }, self.layout.abi.longs())?;
        if range.is_empty() {
            return Ok(0);
        }
        match advice {
            Advice::Privileged => return Err(Errno::NotPermitted.into()),
            Advice::Unheld => return Err(Failure::Unsupported(Case::MemoryAdvice)),
            Advice::Hint | Advice::Discard | Advice::Lazy => {}
        }
        let (mut reached, mut hole) = (range.start, false);
        while let Some(area) = self.layout.areas.at_or_above(reached).filter(|area| area.start < range.end && reached < range.end) {
            hole |= area.start > reached;
            let part = area.start.max(reached)..area.end.min(range.end);
            // (固定した所の内容は捨てられない)
            if area.locked && matches!(advice, Advice::Discard | Advice::Lazy) {
                return Err(Errno::Invalid.into());
            }
            match (advice, area.kind) {
                (Advice::Discard, Kind::Private | Kind::Unreserved | Kind::Stack) => self.space.unmap(&part)?.map_err(no_memory)?,
                (Advice::Discard, Kind::Object(_)) => return Err(Failure::Unsupported(Case::MemoryAdvice)),
                (Advice::Lazy, Kind::Object(_) | Kind::Shared(_) | Kind::Absent(_) | Kind::Shown(_) | Kind::Kernel(_)) => return Err(Errno::Invalid.into()),
                // (分け合う所とファイルの所は、捨てても同じ内容がまた読める)
                (Advice::Discard, Kind::Shared(_) | Kind::Absent(_) | Kind::Shown(_) | Kind::Kernel(_)) | (Advice::Lazy, Kind::Private | Kind::Unreserved | Kind::Stack) | (Advice::Hint | Advice::Privileged | Advice::Unheld, _) => {}
            }
            reached = part.end;
        }
        if hole || reached < range.end { Err(Errno::NoMemory.into()) } else { Ok(0) }
    }

    /// `prctl(PR_SET_VMA, PR_SET_VMA_ANON_NAME)`: 無名の所に名前を付けるか外す。
    ///
    /// # 契約
    /// - 拒む: 境でない番地は EINVAL、ファイルを映す所は (その前までは効いて) EBADF、対応の無い所があれば (他の所には効いた後で) ENOMEM
    /// - 後: `/proc/<番号>/maps` の無名の行が名前を持つ @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self — 断る所の前までは付けている (Linux と同じ)
    pub(crate) fn name_memory(&mut self, at: u64, len: u64, name: Option<AnonName>) -> Result<u64, Failure> {
        let range = remap::advised(Stretch { at: self.layout.abi.untagged(at), length: len }, self.layout.abi.longs())?;
        let (mut reached, mut hole) = (range.start, false);
        while let Some(area) = self.layout.areas.at_or_above(reached).filter(|area| area.start < range.end && reached < range.end) {
            hole |= area.start > reached;
            let part = area.start.max(reached)..area.end.min(range.end);
            let filed = self.layout.backings.split(&part).iter().any(|piece| piece.backing.is_some());
            match area.kind {
                Kind::Shared(SharedObject::File(_) | SharedObject::Segment(_) | SharedObject::Queue(_)) | Kind::Shown(_) | Kind::Absent(_) => return Err(Errno::BadDescriptor.into()),
                Kind::Private | Kind::Unreserved | Kind::Stack | Kind::Object(_) | Kind::Kernel(_) | Kind::Shared(SharedObject::Anonymous { .. }) if filed => return Err(Errno::BadDescriptor.into()),
                Kind::Private | Kind::Unreserved | Kind::Stack | Kind::Object(_) | Kind::Kernel(_) | Kind::Shared(SharedObject::Anonymous { .. }) => self.layout.backings.name(&part, name.clone()),
            }
            reached = part.end;
        }
        if hole || reached < range.end { Err(Errno::NoMemory.into()) } else { Ok(0) }
    }

    /// msync(2)。ファイルを映す所への書き込みは呼び出しに入る前にファイルへ戻してあるので、ここで書き戻すものは無い。
    ///
    /// # 契約
    /// - 拒む: 知らない旗か境でない番地は EINVAL、対応の無い所があれば ENOMEM
    /// - 後: 0 @test(processes_behave_like_linux)
    pub(crate) fn sync_memory(&self, at: u64, len: u64, flags: u32) -> Result<u64, Failure> {
        let range = remap::synced(Stretch { at: self.layout.abi.untagged(at), length: len }, flags, self.layout.abi.longs())?;
        let mut reached = range.start;
        while let Some(area) = self.layout.areas.at_or_above(reached).filter(|area| area.start <= reached && reached < range.end) {
            // (固定した所は、他の写しを捨てさせられない)
            if area.locked && flags & remap::INVALIDATE != 0 {
                return Err(Errno::Busy.into());
            }
            reached = area.end;
        }
        if reached < range.end { Err(Errno::NoMemory.into()) } else { Ok(0) }
    }

    /// mremap(2)。
    ///
    /// # 契約
    /// - 拒む: 引数は [`remap::remapped`]、今の番地に対応が無いか一つの範囲を超えれば EFAULT、その場で伸ばせず動かせないなら ENOMEM
    /// - 後: 置いた番地。内容は前のもので、伸びた所は 0 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self — 行き先を空けた後で資源が尽きる
    pub(crate) fn remap(&mut self, asked: Asked) -> Result<u64, Failure> {
        let asked = Asked { old: Stretch { at: self.layout.abi.untagged(asked.old.at), ..asked.old }, ..asked };
        let limit = self.layout.abi.task_end();
        let Remap { old, length, place } = remap::remapped(asked, Bounds { word: self.layout.abi.longs(), end: limit })?;
        let Some(area) = self.layout.areas.at_or_above(old.at).filter(|area| area.start <= old.at) else { return Err(Errno::BadAddress.into()) };
        let end = old.at.saturating_add(old.length);
        if matches!(place, Place::Here | Place::Anywhere) && old.length >= length {
            if end > limit {
                return Err(Errno::Invalid.into());
            }
            if old.length > length {
                self.remove(old.at.saturating_add(length), end)?;
            }
            return Ok(old.at);
        }
        match area.kind {
            Kind::Private | Kind::Unreserved | Kind::Kernel(_) => {}
            Kind::Shared(_) if old.length == 0 => return Err(Failure::Unsupported(Case::Remapping)),
            Kind::Stack | Kind::Object(_) | Kind::Shared(_) | Kind::Absent(_) | Kind::Shown(_) => return Err(Failure::Unsupported(Case::Remapping)),
        }
        if old.length == 0 {
            return Err(Errno::Invalid.into());
        }
        if end > area.end {
            return Err(Errno::BadAddress.into());
        }
        if area.kind == Kind::Private && area.prot.allows(Access::Write) && length.saturating_sub(old.length) > MACHINE_MEMORY {
            return Err(Errno::NoMemory.into());
        }
        if self.layout.areas.count() >= self.layout.area_limit {
            return Err(Errno::NoMemory.into());
        }
        // (名前の違う所は、Linux では別の範囲)
        let Naming::Uniform(label) = self.layout.backings.naming(&(old.at..end)) else { return Err(Errno::BadAddress.into()) };
        // (動かすだけなら量は増えない。決まった番地へは、そこにあるものを外してから数える)
        let added = length.saturating_sub(old.length);
        let replaced = match place {
            Place::At(to) => to..to.saturating_add(length),
            Place::Here | Place::Anywhere | Place::Beside => 0..0,
        };
        if added > 0 && !self.admits(&replaced, added, is_data(&area)) {
            return Err(Errno::NoMemory.into());
        }
        let grown = old.at.saturating_add(length);
        let growth = length.saturating_sub(old.length);
        if area.locked && !self.layout.allowance.holds(self.locked_bytes().saturating_add(growth)) {
            return Err(Errno::Again.into());
        }
        let start = match place {
            Place::Here | Place::Anywhere if end == area.end && grown <= limit && self.is_clear(end, grown) => {
                self.layout.areas.insert(Area { start: end, end: grown, prot: area.prot, kind: area.kind, locked: area.locked });
                self.layout.backings.name(&(end..grown), label);
                return Ok(old.at);
            }
            Place::Here => return Err(Errno::NoMemory.into()),
            Place::Anywhere => self.place_for(0, length, true)?,
            Place::At(to) => {
                let to = self.fixed(to, length)?;
                self.remove(to, to.saturating_add(length))?;
                to
            }
            Place::Beside => return Err(Failure::Unsupported(Case::Remapping)),
        };
        self.move_pages(old.at..old.at.saturating_add(old.length.min(length)), start, area.prot)?;
        self.layout.areas.insert(Area { start, end: start.saturating_add(length), prot: area.prot, kind: area.kind, locked: area.locked });
        self.remove(old.at, end)?;
        self.layout.backings.name(&(start..start.saturating_add(length)), label);
        // (カーネルは、vDSO を動かすと戻り先の番地も移す)
        if old.at == self.layout.trampoline {
            self.layout.trampoline = start;
        }
        Ok(start)
    }

    /// `from` に置いてある内容を `to` からの同じ所へ移す。内容の実体は変わらないので、固定したページは移した先と同じ内容を持つ。
    /// `from` の対応は呼ぶ側がすぐに外す。
    pub(super) fn move_pages(&mut self, from: Range<u64>, to: u64, prot: Prot) -> Result<(), Failure> {
        self.space.alias(&from, to, prot)?;
        Ok(())
    }
}
