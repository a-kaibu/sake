//! 置いた範囲を外す・権限を変える・置く・ファイルに合わせる (munmap・mprotect・msync・mmap)。

use kome::Access;
use sake_files::Files;
use sake_files::Refusal;
use sake_files::store::Store;
use sake_geom::Span;
use sake_guestmem::region::Region;
use sake_macho::END as USER_END;
use sake_process::abort::Abort;
use sake_process::areas::{Area, Kind, Wanted, lowest_gap, Marks};
use sake_process::space::PAGE_BYTES;

use super::request::{self, SEARCH_LOWEST};
use super::{Failure, MAP_SHARED, MAP_TPRO, MS_ASYNC, MS_SYNC, PROT_ANY, PROT_REFUSED, PROT_SIGNS, PROT_WRITE, ProcessMemory, Request, Source, protection, range_end, room};
use crate::end::Case;
use crate::shares::unused;

const NO_MEMORY: u8 = 12;
const INVALID: u8 = 22;

impl<R: Region> ProcessMemory<'_, R> {
    /// page zero の番地を求める使い方は、本物で確かめていない。
    pub(super) const fn above_page_zero(&self, at: u64) -> Result<(), Failure> {
        if at < self.layout.lowest { Err(Failure::Unmeasured(Case::PageZero)) } else { Ok(()) }
    }

    /// `start` から `end` までの使われている所を、隙間なく並んでいれば番地の昇順に。
    ///
    /// # 契約
    /// - 拒む: 使われていない所があれば ENOMEM
    /// - 後: 範囲に掛かる全ての範囲 @test(memory_answers_as_macos_did)
    pub(super) fn mapped(&self, start: u64, end: u64) -> Result<Vec<Area>, Failure> {
        let mut at = start;
        let mut found = Vec::new();
        while at < end {
            let area = self.layout.areas.at_or_above(at).filter(|area| area.start <= at).ok_or(Failure::NoMemory)?;
            at = area.end;
            found.push(area);
        }
        Ok(found)
    }

    /// `madvise` の範囲。受けるなら `None`、断るなら errno。
    ///
    /// # 契約
    /// - 後: 長さ 0 と全部が対応する範囲は受け、page zero は ENOMEM、対応の外へ出る範囲は EINVAL @test(advice_is_taken_over_mapped_pages)
    ///
    /// # Errors
    /// 対応の無い所から始まる範囲は確かめていない。
    pub fn advisable(&self, Span { start: at, len: size }: Span<u64>) -> Result<Option<u8>, Failure> {
        if size == 0 {
            return Ok(None);
        }
        if at < self.layout.lowest {
            return Ok(Some(NO_MEMORY));
        }
        let start = at & !PAGE_BYTES.wrapping_sub(1);
        let end = range_end(start, size.saturating_add(at.wrapping_sub(start))).ok_or(Refusal::Invalid)?;
        if self.mapped(start, end).is_ok() {
            Ok(None)
        } else if self.mapped(start, start.saturating_add(PAGE_BYTES)).is_ok() {
            Ok(Some(INVALID))
        } else {
            Err(Failure::Unmeasured(Case::Address))
        }
    }

    /// `start` から `end` までを空ける。
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> Result<(), Failure>)]
    pub(super) fn clear(&mut self, start: u64, end: u64) -> Result<(), Failure> {
        let end = end.min(USER_END);
        if self.layout.areas.overlaps(&(start..end)) {
            self.space.unmap(&(start..end))?.map_err(Abort::Limit)?;
            self.layout.areas.remove(&(start..end));
            let areas = self.layout.areas.as_slice();
            self.layout.sources.retain(|source| areas.iter().any(|area| area.kind == Kind::Absent(source.number)));
        }
        Ok(())
    }

    /// munmap(2)。
    ///
    /// # 契約
    /// - 拒む: `at` がページの境でない、長さが 0、終わりが 64 ビットに収まらないなら EINVAL、page zero なら確かめていない使い方
    /// - 後: 範囲には何も対応していない。初めから何も無くてもよい @test(memory_answers_as_macos_did)
    /// - 失敗: 変えうる self — 資源の上限なら何も変えない @test(memory_out_of_resources_stops)
    #[flux_rs::spec(fn(&mut Self, Span<u64>) -> Result<(), Failure>)]
    pub fn unmap(&mut self, Span { start: at, len: size }: Span<u64>) -> Result<(), Failure> {
        let end = range_end(at, size).filter(|end| *end > at).ok_or(Refusal::Invalid)?;
        self.above_page_zero(at)?;
        self.clear(at, end)
    }

    /// mprotect(2)。
    ///
    /// # 契約
    /// - 拒む: `at` がページの境でないか断る旗なら EINVAL、対応の無い所があれば ENOMEM、書けない記述子で共有したファイルに書く権限を足すなら EACCES。page zero、署名の旗、権限の上限を知らない範囲 (実行ファイルとスタック) に権限を足すのは確かめていない使い方
    /// - 後: 範囲の権限は `bits` のもの @test(memory_answers_as_macos_did)
    /// - 失敗: 変えうる self — 断れば何も変えない @test(memory_answers_as_macos_did)
    #[flux_rs::spec(fn(&mut Self, Span<u64>, u32) -> Result<(), Failure>)]
    pub fn protect(&mut self, Span { start: at, len: size }: Span<u64>, bits: u32) -> Result<(), Failure> {
        let end = range_end(at, size).ok_or(Refusal::Invalid)?;
        if end == at {
            return Ok(());
        }
        self.above_page_zero(at)?;
        // (先頭のページだけは、旗より先に見る)
        self.mapped(at, at.saturating_add(1))?;
        if bits & PROT_REFUSED != 0 {
            return Err(Refusal::Invalid.into());
        }
        if bits & PROT_SIGNS != 0 {
            return Err(Failure::Unmeasured(Case::Signing));
        }
        let prot = protection(bits);
        let raises = |area: &Area| [Access::Read, Access::Write, Access::Execute].into_iter().any(|access| prot.allows(access) && !area.prot.allows(access));
        let areas = self.mapped(at, end)?;
        if bits & PROT_WRITE != 0 && areas.iter().any(|area| self.layout.shares.is_read_only(area)) {
            return Err(Refusal::Denied.into());
        }
        if areas.iter().any(|area| area.kind == Kind::Object(0) && raises(area)) {
            return Err(Failure::Unmeasured(Case::MaximumProtection));
        }
        self.space.protect(&(at..end), prot)?.map_err(Abort::Limit)?;
        // (共有する写しは、書かれた印を付けられるように、次に触れたときに置き直す)
        for area in areas.iter().filter(|area| matches!(area.kind, Kind::Shown(_))) {
            self.space.unmap(&(area.start.max(at)..area.end.min(end)))?.map_err(Abort::Limit)?;
        }
        self.layout.areas.protect(&(at..end), prot);
        Ok(())
    }

    /// msync(2)。共有する対応づけの書いたものは、どのシステムコールの前にも [`ProcessMemory::settle`] がファイルへ戻してある。
    ///
    /// # 契約
    /// - 拒む: `at` がページの境でない、長さが 0、相いれない旗なら EINVAL、対応の無い所があれば ENOMEM、page zero なら確かめていない使い方
    /// - 後: 範囲の全てが対応している @test(memory_answers_as_macos_did)
    pub fn sync(&self, Span { start: at, len: size }: Span<u64>, flags: u32) -> Result<(), Failure> {
        let end = range_end(at, size).filter(|end| *end > at).ok_or(Refusal::Invalid)?;
        if flags & MS_ASYNC != 0 && flags & MS_SYNC != 0 {
            return Err(Refusal::Invalid.into());
        }
        self.above_page_zero(at)?;
        self.mapped(at, end).map(|_| ())
    }

    /// mmap(2)。
    ///
    /// # 契約
    /// - 拒む: macOS と同じ順に、正しくない長さ・旗・番地・印なら EINVAL、開いていない記述子なら EBADF、開き方の許さない権限なら EACCES、置く所が無ければ ENOMEM。4 GiB より下と page zero は確かめていない使い方
    /// - 後: 置いた番地 (ファイルなら、ページの中の位置を足す)。長さが 0 なら何も置かずに 0。ファイルの内容は、共有するなら常に同じもの、しないなら今のもので後の書き込みは見えない @test(memory_answers_as_macos_did)
    /// - 失敗: 変えうる self, files — 決まった番地へ置くとき、前の対応を外した後で資源が尽きる @test(memory_out_of_resources_stops)
    #[flux_rs::spec(fn<S>(&mut Self, &mut Files<S>, Request) -> Result<u64, Failure>)]
    pub fn map<S: Store>(&mut self, files: &mut Files<S>, request: Request) -> Result<u64, Failure> {
        let shape = request::shape(&request).ok_or(Refusal::Invalid)?;
        let request::Shape { within, from, bytes, anonymous, .. } = shape;
        let Request { protection: bits, flags, fd, .. } = request;
        let file = if anonymous {
            None
        } else {
            let file = files.file(fd)?.ok_or(Refusal::Invalid)?;
            let (access, shared) = (files.opened(fd)?.access, flags & MAP_SHARED != 0);
            let bits = bits & PROT_ANY;
            if shared && !access.writes() && bits & PROT_WRITE != 0 || bits != 0 && !access.reads() {
                return Err(Refusal::Denied.into());
            }
            Some((file, shared.then_some(access.writes())))
        };
        let placement = request::placement(&request, &shape, self.layout.lowest).map_err(|unplaceable| match unplaceable {
            request::Unplaceable::NoMemory => Failure::NoMemory,
            request::Unplaceable::LowAddress => Failure::Unmeasured(Case::LowAddress),
            request::Unplaceable::PageZero => Failure::Unmeasured(Case::PageZero),
        })?;
        let start = match placement {
            request::Placement::Nothing => return Ok(0),
            request::Placement::Fixed(start) => start,
            request::Placement::Above(wish) => self.room(wish, bytes).ok_or(Failure::NoMemory)?,
        };
        let end = start.checked_add(bytes).filter(|end| *end <= USER_END).ok_or(Failure::NoMemory)?;
        self.clear(start, end)?;
        let prot = protection(if flags & MAP_TPRO != 0 { bits & !PROT_WRITE } else { bits });
        let origin = start.wrapping_sub(from);
        let kind = match file {
            None => Kind::Private,
            Some((file, Some(writable))) => Kind::Shown(self.layout.shares.add(files, file, origin, writable)?),
            Some((file, None)) => {
                let number = unused(self.layout.sources.iter().map(|source| source.number))?;
                self.layout.sources.push(Source { number, file, origin });
                Kind::Absent(number)
            }
        };
        self.layout.areas.insert(Area { start, end, prot, kind, locked: false, marks: Marks::default() });
        self.follow(files)?;
        Ok(if anonymous { start } else { start.saturating_add(within) })
    }

    /// 番地 `wish` から上の、`bytes` バイトが入る最初の空き。`wish` が 0 なら、置ける最も低い番地から。
    ///
    /// # 契約
    /// - 拒む: 入る空きが無ければ `None`
    /// - 後: `wish` 以上のページの境で、どの使われている範囲とも重ならない @test(memory_answers_as_macos_did)
    pub(super) fn room(&self, wish: u64, bytes: u64) -> Option<u64> {
        let low = wish.checked_next_multiple_of(PAGE_BYTES)?.max(SEARCH_LOWEST).max(self.layout.lowest);
        lowest_gap(self.layout.areas.as_slice(), &(low..USER_END), Wanted { len: bytes, gap: 0 })
    }

    /// 共有する対応づけに書かれたものを、ファイルへ戻す。ファイルの層を使う前に必ず呼ぶ。
    ///
    /// # 契約
    /// - 後: ファイルの内容は、対応づけが見せるものと同じ @test(memory_answers_as_macos_did)
    /// - 失敗: 変えうる self, files — 途中まで戻すことがある @test(memory_out_of_resources_stops)
    pub fn settle<S: Store>(&mut self, files: &mut Files<S>) -> Result<(), Abort> {
        self.layout.shares.settle(&mut self.space, &self.layout.areas, files)
    }

    /// 終わるプロセスの対応づけを全て外し、使っていたファイルを手放す。
    ///
    /// # 契約
    /// - 後: どの番地も使われておらず、対応づけに書かれたものはファイルにある @test(shared_mappings_follow_the_file)
    /// - 失敗: 変えうる self, files — 途中まで戻すことがある @test(memory_out_of_resources_stops)
    pub fn leave<S: Store>(&mut self, files: &mut Files<S>) -> Result<(), Abort> {
        self.space.unmap(&(0..USER_END))?.map_err(Abort::Limit)?;
        self.layout.areas.remove(&(0..USER_END));
        self.layout.sources.clear();
        self.layout.shares.follow(&mut self.space, &self.layout.areas, files)
    }

    /// 対応づけを、変わったファイルに合わせる: 共有する写しを読み直し、新しく内容のできたページをその内容で置く。ファイルの内容を変えた後に必ず呼ぶ。
    ///
    /// # 契約
    /// - 拒む: ファイルの層の失敗、kome の失敗と資源の上限なら `Failure`
    /// - 後: ファイルの終わりを含むページまでは、今の内容か、前に置いた内容がある @test(memory_answers_as_macos_did)
    /// - 失敗: 変えうる self, files — 前のページを置いた後で止まる @test(memory_out_of_resources_stops)
    pub fn follow<S: Store>(&mut self, files: &mut Files<S>) -> Result<(), Failure> {
        self.layout.shares.follow(&mut self.space, &self.layout.areas, files)?;
        let absent: Vec<(Area, Source)> = self.layout.areas.as_slice().iter().filter_map(|area| Some((*area, *self.layout.sources.iter().find(|source| area.kind == Kind::Absent(source.number))?))).collect();
        for (area, source) in absent {
            let from = area.start.wrapping_sub(source.origin);
            let left = files.length(source.file)?.saturating_sub(from).min(area.end.saturating_sub(area.start));
            let Some(left) = left.checked_next_multiple_of(PAGE_BYTES).filter(|left| *left > 0) else { continue };
            let mut contents = Vec::new();
            room(&mut contents, usize::try_from(left).map_err(|_| Abort::Limit(kome::Resource::HostMemory))?)?;
            files.contents(source.file, from, &mut contents)?;
            let end = area.start.saturating_add(left);
            self.space.place(&(area.start..end), area.prot, &contents)?.map_err(Abort::Limit)?;
            self.layout.areas.remove(&(area.start..end));
            self.layout.areas.insert(Area { end, kind: Kind::Private, ..area });
        }
        Ok(())
    }
}
