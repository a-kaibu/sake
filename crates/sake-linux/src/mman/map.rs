//! 対応づけと、置き場所の決め方と、brk。

use super::{Direction, Failure, FileMap, Source};
use sake_linux_core::maps::Backing;
use kome::Access;
use sake_mem::guest::len64;
use sake_guestmem::region::Region;
use sake_process::abort::Abort;
use sake_process::areas::{Wanted, Area, Kind, SharedObject, highest_gap, lowest_gap, Marks};
use sake_process::space::{PAGE_BYTES, page_down, page_up};
use crate::end::{Case, End, state};
use crate::errno::Errno;
use super::smaps::asked_marks;
use super::{SEARCH_LOWEST, GUARD_GAP, MACHINE_MEMORY, ERRORS, PROT_READ, PROT_WRITE, PROT_EXEC, MAP_TYPE, MAP_SHARED, MAP_PRIVATE, MAP_FIXED, MAP_ANONYMOUS, MAP_GROWSDOWN, MAP_LOCKED, MAP_NORESERVE, MAP_HUGETLB, MAP_FIXED_NOREPLACE, ProcessMemory, highest_aligned, refused_pipe};

impl<R: Region> ProcessMemory<'_, R> {
    /// mmap2(2) の、ファイルの無いマッピング。`file` は、引数の記述子が開いていればその向き。
    ///
    /// # 契約
    /// - 拒む: Linux と同じ順に、開いていない記述子なら EBADF、長さが 0 か正しくない種類・番地なら EINVAL、低すぎる番地なら EPERM、上書きしない指定で塞がっていれば EEXIST、空きか資源が無いか、機械のメモリより多くを書けるようにすれば ENOMEM、標準の入出力なら [`refused_pipe`] の答え。大きなページ・メモリに留める・下へ伸びる指定は扱わない使い方
    /// - 後: `bits` の権限の 0 のページを置いた番地。決まった番地が errno の値と同じなら、何も置かずにその値 @test(memory_calls_match_linux)
    /// - 失敗: 変えうる self — 決まった番地へ置くとき、前の対応を外した後で資源が尽きる @test(memory_calls_match_linux)
    #[flux_rs::spec(fn(&mut Self, u64, u64, u32, u32, Option<Direction>) -> Result<u64, Failure>)]
    pub(crate) fn map(&mut self, hint: u64, len: u64, bits: u32, flags: u32, file: Option<Direction>) -> Result<u64, Failure> {
        let mut anonymous = flags & MAP_ANONYMOUS != 0;
        if let Some(Direction::Device { zero, reads, writes, shifted }) = file && !anonymous {
            if !reads || (flags & MAP_TYPE == MAP_SHARED && bits & PROT_WRITE != 0 && !writes) {
                return Err(Errno::Access.into());
            }
            if !zero {
                return Err(Errno::NoDevice.into());
            }
            // (実行できる対応づけは、装置の置かれた所の設定による)
            // (分け合う対応づけは、指した位置から先が無いと読めないので、位置を指すものは扱わない)
            if bits & PROT_EXEC != 0 || (shifted && flags & MAP_TYPE == MAP_SHARED) {
                return Err(Failure::Unsupported(Case::FileMapping));
            }
            anonymous = true;
        }
        if !anonymous && file.is_none() {
            return Err(Errno::BadDescriptor.into());
        }
        if anonymous && flags & MAP_HUGETLB != 0 {
            return Err(Failure::Unsupported(Case::HugePages));
        }
        if len == 0 {
            return Err(Errno::Invalid.into());
        }
        if self.layout.areas.count() > self.layout.area_limit {
            return Err(Errno::NoMemory.into());
        }
        let bytes = page_up(len);
        let replaces = flags & MAP_FIXED_NOREPLACE == 0;
        let chosen = flags & MAP_FIXED != 0 || !replaces;
        if bytes > self.layout.abi.longest(self.layout.lowest) {
            return Err(Errno::NoMemory.into());
        }
        // カーネルの中で失敗を表す値 (-4095 から -1) と同じ番地は、失敗として、そのままゲストへ返る。
        if chosen && hint > ERRORS {
            return Ok(hint);
        }
        let start = if chosen { self.fixed(hint, bytes)? } else { self.place_for(hint, bytes, flags & MAP_TYPE != MAP_SHARED)? };
        let end = start.saturating_add(bytes);
        let occupied = self.layout.areas.overlaps(&(start..end));
        if !replaces && occupied {
            return Err(Errno::Exists.into());
        }
        if flags & MAP_LOCKED != 0 {
            return Err(Failure::Unsupported(Case::Locked));
        }
        let kind = flags & MAP_TYPE;
        if let Some(direction) = file.filter(|_| !anonymous) {
            return Err(refused_pipe(direction, kind, bits));
        }
        if kind != MAP_SHARED && kind != MAP_PRIVATE {
            return Err(Errno::Invalid.into());
        }
        if flags & MAP_GROWSDOWN != 0 {
            return Err(if kind == MAP_SHARED { Errno::Invalid.into() } else { Failure::Unsupported(Case::GrowsDown) });
        }
        let (prot, reserves) = (self.asked(bits), flags & MAP_NORESERVE == 0);
        if reserves && (kind == MAP_SHARED || prot.allows(Access::Write)) && bytes > MACHINE_MEMORY {
            return Err(Errno::NoMemory.into());
        }
        if !self.admits(&(start..end), bytes, kind == MAP_PRIVATE && prot.allows(Access::Write)) {
            return Err(Errno::NoMemory.into());
        }
        if occupied {
            self.remove(start, end)?;
        }
        let kind = match kind {
            MAP_SHARED => Kind::Shared(SharedObject::Anonymous { maker: self.layout.serial, number: self.layout.number() }),
            _ if reserves => Kind::Private,
            _ => Kind::Unreserved,
        };
        self.layout.areas.insert(Area { start, end, prot, kind, locked: false, marks: asked_marks(flags) });
        Ok(start)
    }

    /// 普通のファイルの `MAP_PRIVATE`。`part` は指した位置からのファイルの内容 (`len` を超えた分は使わない)。内容の最後の
    /// ページの残りは 0 で、内容の無いページに触れると SIGBUS になる。内容は対応づけた時のもの (Linux は、書く前の
    /// ページに後のファイルの変更が見えることがあるが、POSIX はどちらも許す)。
    ///
    /// # 契約
    /// - 拒む: 長さと番地と権限は [`ProcessMemory::map`] と同じ。大きなページの指定は EINVAL
    /// - 後: 置いた番地 @test(file_mappings_match_linux)
    /// - 失敗: 変えうる self — 場所を取った後で資源が尽きる @test(file_mappings_match_linux)
    #[flux_rs::spec(fn(&mut Self, FileMap, Option<Source>, &[u8]) -> Result<u64, Failure>)]
    pub(crate) fn map_file(&mut self, request: FileMap, mapped: Option<Source>, part: &[u8]) -> Result<u64, Failure> {
        let FileMap { at, len, bits, flags, .. } = request;
        if flags & MAP_HUGETLB != 0 {
            return Err(Errno::Invalid.into());
        }
        // 場所と権限の決まりは、自分だけの無名の対応づけと同じ。
        let start = self.map(at, len, bits, flags | MAP_ANONYMOUS, None)?;
        if start > ERRORS {
            return Ok(start);
        }
        let end = start.saturating_add(page_up(len));
        let shown = page_up(len64(part.len())).min(end.saturating_sub(start));
        let middle = start.saturating_add(shown);
        let prot = self.asked(bits);
        self.remove(start, end)?;
        let number = self.layout.number();
        if start < middle {
            let length = usize::try_from(shown).map_err(|_| Errno::NoMemory)?;
            let mut contents: Vec<u8> = part.iter().copied().take(length).collect();
            contents.resize(length, 0);
            self.space.place(&(start..middle), prot, &contents)?.map_err(Abort::Limit)?;
            self.layout.areas.insert(Area { start, end: middle, prot, kind: Kind::Object(number), locked: false, marks: asked_marks(flags) });
        }
        if middle < end {
            self.layout.areas.insert(Area { start: middle, end, prot, kind: Kind::Absent(number), locked: false, marks: asked_marks(flags) });
        }
        // (ファイルの終わりより後のページも、対応の並びではそのファイルの所)
        if let Some(Source { file }) = mapped {
            self.layout.backings.set(&(start..end), Backing { file, offset: request.offset });
        }
        Ok(start)
    }

    /// `at` への `access` の失敗が、ファイルの終わりより後のページに触れたものか (SIGBUS)。
    ///
    /// # 契約
    /// - 後: 内容の無いファイルのページで、権限がある番地なら真 @test(file_mappings_match_linux)
    #[must_use]
    pub(crate) fn past_file(&self, at: u64, access: Access) -> bool {
        self.layout.areas.at_or_above(at).is_some_and(|area| area.start <= at && matches!(area.kind, Kind::Absent(_)) && area.prot.allows(access)) || self.past_view(at, access)
    }

    /// `start` から `end` までと、その上のスタックの下の隙間が空いているか。
    ///
    /// # 契約
    /// - 後: 使われている所にも、スタックの下の隙間にも重ならなければ真 @test(memory_calls_match_linux)
    pub(super) fn is_clear(&self, start: u64, end: u64) -> bool {
        self.layout.areas.at_or_above(start).is_none_or(|area| end <= area.guarded_start(GUARD_GAP))
    }

    /// 決まった番地 `start` を確かめる。
    pub(super) const fn fixed(&self, start: u64, bytes: u64) -> Result<u64, Failure> {
        if start.saturating_add(bytes) > self.layout.abi.task_end() {
            return Err(Failure::Errno(Errno::NoMemory));
        }
        if page_down(start) != start {
            return Err(Failure::Errno(Errno::Invalid));
        }
        if start < self.layout.lowest {
            return Err(Failure::Errno(Errno::NotPermitted));
        }
        Ok(start)
    }

    /// `bytes` バイトが入る空き。上から下へ探し、無ければ下から上へ探す。
    ///
    /// # 契約
    /// - 拒む: 入る空きが無ければ `None`
    /// - 後: 使われている所にも、スタックの下の隙間にも重ならない先頭 @test(memory_calls_match_linux)
    pub(super) fn free(&self, bytes: u64) -> Option<u64> {
        let areas = self.layout.areas.as_slice();
        highest_gap(areas, &(SEARCH_LOWEST..self.layout.top), Wanted { len: bytes, gap: GUARD_GAP }).or_else(|| lowest_gap(areas, &(self.layout.abi.bottom_up_base()..self.layout.abi.task_end()), Wanted { len: bytes, gap: GUARD_GAP }))
    }

    /// 望む番地 `hint` (0 なら無し) から、`bytes` バイトを置く番地を決める。`private` は、このプロセスだけのページか。
    ///
    /// # 契約
    /// - 拒む: 入る空きが無ければ ENOMEM
    /// - 後: 望む番地が空いていればそのページ、そうでなければ最も高い空き。望む番地が無く、大きなページの倍数の長さなら、その境に揃える @test(sake-linux mman::tests::arm64_places_memory_where_linux_does)
    pub(super) fn place_for(&self, hint: u64, bytes: u64, private: bool) -> Result<u64, Failure> {
        let limit = self.layout.abi.task_end();
        let hint = page_down(hint);
        if hint != 0 {
            let start = hint.max(self.layout.raised);
            let end = start.saturating_add(bytes);
            if end <= limit && self.is_clear(start, end) {
                return Ok(start);
            }
        }
        let huge = self.layout.abi.huge_page().filter(|huge| hint == 0 && private && bytes.checked_rem(*huge) == Some(0));
        huge.and_then(|huge| self.free(bytes.checked_add(huge)?).map(|start| highest_aligned(start, huge)))
            .or_else(|| self.free(bytes))
            .ok_or(Failure::Errno(Errno::NoMemory))
            .and_then(|start| if start < self.layout.lowest { Err(Failure::Errno(Errno::NotPermitted)) } else { Ok(start) })
    }

    /// brk(2)。置けなければ今の値を返す (失敗を表す値は無い)。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 動かせれば `to`、動かせなければ今までの値 (縮める範囲に何も置かれていない場合も)。広げた所は 0 @test(memory_calls_match_linux)
    /// - 失敗: 変えうる self — 外すか置く途中で止まる @test(memory_calls_match_linux)
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<u64, End>)]
    pub(crate) fn set_break(&mut self, to: u64) -> Result<u64, End> {
        let now = self.layout.break_now;
        if to < self.layout.break_start {
            return Ok(now);
        }
        let (old, new) = (page_up(self.layout.break_now), page_up(to));
        if new < old {
            // 縮める先に何も置かれていなければ (munmap で外した後)、Linux は断る。
            if self.is_clear(new, old) {
                return Ok(now);
            }
            match self.remove(new, old) {
                Ok(()) => {}
                Err(Failure::Errno(_)) => return Ok(now),
                Err(Failure::End(end)) => return Err(end),
                Err(Failure::Unsupported(_) | Failure::Killed(_) | Failure::Waits(_)) => return Err(state("対応を外すだけの操作が扱えない使い方になった")),
            }
        } else if new > old {
            let reach = new.saturating_add(PAGE_BYTES);
            let blocked = new > self.layout.abi.task_end() || !self.is_clear(old, reach);
            let limited = !self.layout.memory_limit.extends_break() || !self.admits(&(old..old), new.saturating_sub(old), true);
            if blocked || limited || new.saturating_sub(old) > MACHINE_MEMORY || self.layout.areas.count() > self.layout.area_limit {
                return Ok(now);
            }
            self.layout.areas.insert(Area { start: old, end: new, prot: self.asked(PROT_READ | PROT_WRITE), kind: Kind::Private, locked: false, marks: Marks::default() });
        }
        self.layout.break_now = to;
        Ok(to)
    }
}
