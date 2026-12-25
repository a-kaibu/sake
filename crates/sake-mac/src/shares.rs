//! ファイルと内容を共有する対応づけ (mmap の MAP_SHARED)。
//!
//! 一つのファイルの内容は、幾つ対応づけても一つの写し ([`Shared`]) で、どの番地から書いても全ての番地で変わる。ファイルの層の内容とは、
//! 次の二つで同じに保つ。どちらもシステムコールの境で行う。ゲストの命令は、その間にファイルの層を見られない。
//!
//! - ゲストが写しへ書いた分: ページは初めは読むだけにして置き、書かれたときの失敗で印を付ける。システムコールの前に、印のあるページを
//!   ファイルへ戻す ([`Shares::settle`])。
//! - ファイルが変わった分: 変わった所をファイルの層が知らせるので、写しを読み直す ([`Shares::follow`])。
//!
//! 番地に置いたものはいつでも外してよい。使われている範囲の表が残り、次に触れたときに置き直す。

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use kome::{Access, Resource};
use sake_files::store::Store;
use sake_files::{FileId, Files, Refusal, Watched};
use sake_guestmem::region::Region;
use sake_process::abort::Abort;
use sake_process::areas::{Area, Areas, Kind};
use sake_process::demand::Growth;
use sake_process::space::{PAGE_BYTES, Shared, Space, granting};

use crate::end::fault;
use crate::mman::room;

/// 一度に写しを作る幅。
const CHUNK: u64 = 64 * PAGE_BYTES;
/// ページのバイト数。
const PAGE_LEN: usize = 1 << sake_guestmem::PAGE_BITS;

/// 一つの対応づけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct View {
    /// 使われている範囲の表での番号 ([`Kind::Shown`])。
    number: u32,
    file: FileId,
    /// ファイルの位置 0 に当たる番地 (2^64 で回る)。
    origin: u64,
    /// 書く権限を足せるか (記述子が書けたか)。
    writable: bool,
}

/// 一つのファイルの写し。
#[derive(Debug)]
struct Copy {
    watched: Watched,
    /// 触れた所の内容。鍵はファイルの中の位置で、[`CHUNK`] の倍数。
    chunks: BTreeMap<u64, Shared>,
    /// ファイルへ戻していないページの、ファイルの中の位置。
    dirty: BTreeSet<u64>,
}

/// 一つのプロセスの、共有する対応づけの全て。
#[derive(Debug, Default)]
pub(crate) struct Shares {
    views: Vec<View>,
    copies: Vec<Copy>,
}

/// 使われている範囲に触れたときの決まり。スタックは初めから全ての大きさがあり、どの範囲も伸びない。
pub(crate) struct Touching<'a, S> {
    pub shares: &'a mut Shares,
    pub files: &'a mut Files<S>,
}

/// 写しとファイルの間を写せなかったときの、実行を止める理由。
const fn stopped(failure: sake_files::Failure) -> Abort {
    match failure {
        sake_files::Failure::Refused(Refusal::NoSpace) => Abort::Limit(Resource::HostMemory),
        sake_files::Failure::Refused(_) => fault("ファイルの内容の置き場所が壊れた"),
        sake_files::Failure::Unmeasured(_) => fault("写しのファイルが普通のファイルでない"),
        sake_files::Failure::Broken(what) => fault(what),
    }
}

/// `size` バイトのファイルの、内容を見せるページの終わり。
fn shown_end(size: u64) -> Result<u64, Abort> {
    size.checked_next_multiple_of(PAGE_BYTES).ok_or(fault("ファイルが長すぎる"))
}

/// `at` を含む写しの区切りの始まり。
const fn chunk_of(at: u64) -> u64 {
    at.saturating_sub(at % CHUNK)
}

impl Copy {
    /// `base` からの区切りの写しを、無ければファイルから作る。
    #[flux_rs::spec(fn<R, S>(&mut Self, &mut Space<R>, &mut Files<S>, u64) -> Result<&Shared, Abort>)]
    fn chunk<R: Region, S: Store>(&mut self, space: &mut Space<R>, files: &mut Files<S>, base: u64) -> Result<&Shared, Abort> {
        match self.chunks.entry(base) {
            Entry::Occupied(entry) => Ok(entry.into_mut()),
            Entry::Vacant(entry) => {
                let shared = space.share(CHUNK)?.map_err(Abort::Limit)?;
                match read_over(space, files, self.watched.file(), &shared, base, base..base.saturating_add(CHUNK)) {
                    Ok(()) => Ok(entry.insert(shared)),
                    Err(abort) => {
                        space.release(shared)?;
                        Err(abort)
                    }
                }
            }
        }
    }

    /// 印のあるページをファイルへ戻す。
    fn put_back<R: Region, S: Store>(&mut self, space: &Space<R>, files: &mut Files<S>) -> Result<Option<Range<u64>>, Abort> {
        let dirty = std::mem::take(&mut self.dirty);
        for at in &dirty {
            let base = chunk_of(*at);
            let shared = self.chunks.get(&base).ok_or(fault("書かれたページの写しが無い"))?;
            let mut page = [0; PAGE_LEN];
            space.read_shared(shared, at.saturating_sub(base), &mut page)?;
            files.put_back(&self.watched, *at, &page).map_err(stopped)?;
        }
        Ok(dirty.first().zip(dirty.last()).map(|(first, last)| *first..last.saturating_add(PAGE_BYTES)))
    }
}

/// ファイルの `range` の今の内容と続く 0 を、`base` からの写し `shared` へ書く。
#[flux_rs::spec(fn<R, S>(&mut Space<R>, &mut Files<S>, FileId, &Shared, u64, Range<u64>) -> Result<(), Abort>)]
fn read_over<R: Region, S: Store>(space: &mut Space<R>, files: &mut Files<S>, file: FileId, shared: &Shared, base: u64, range: Range<u64>) -> Result<(), Abort> {
    let mut contents = Vec::new();
    room(&mut contents, usize::try_from(range.end.saturating_sub(range.start)).map_err(|_| Abort::Limit(Resource::HostMemory))?)?;
    files.contents(file, range.start, &mut contents).map_err(stopped)?;
    space.write_shared(shared, range.start.saturating_sub(base), &contents)
}

impl Shares {
    /// `file` の対応づけを足す。
    ///
    /// # 契約
    /// - 後: 使われている範囲の表に置く番号。ファイルは対応づけが無くなるまで残る @test(shared_mappings_follow_the_file)
    #[flux_rs::spec(fn<S>(&mut Self, &mut Files<S>, FileId, u64, bool) -> Result<u32, sake_files::Failure>)]
    pub(crate) fn add<S: Store>(&mut self, files: &mut Files<S>, file: FileId, origin: u64, writable: bool) -> Result<u32, sake_files::Failure> {
        if self.copies.iter().all(|copy| copy.watched.file() != file) {
            let watched = files.watch(file)?;
            self.copies.push(Copy { watched, chunks: BTreeMap::new(), dirty: BTreeSet::new() });
        }
        let number = unused(self.views.iter().map(|view| view.number))?;
        self.views.push(View { number, file, origin, writable });
        Ok(number)
    }

    /// 範囲 `area` が、書けない記述子の共有する対応づけか。
    ///
    /// # 契約
    /// - 後: mprotect が書く権限を足せないなら真 @test(memory_answers_as_macos_did)
    pub(crate) fn is_read_only(&self, area: &Area) -> bool {
        self.views.iter().any(|view| area.kind == Kind::Shown(view.number) && !view.writable)
    }

    /// 書かれたページを全てファイルへ戻す。ファイルの層を使う前に必ず呼ぶ。
    ///
    /// # 契約
    /// - 後: ファイルの内容は写しと同じで、戻したページはどの番地にも置いていない @test(memory_answers_as_macos_did)
    pub(crate) fn settle<R: Region, S: Store>(&mut self, space: &mut Space<R>, areas: &Areas, files: &mut Files<S>) -> Result<(), Abort> {
        for copy in &mut self.copies {
            if let Some(range) = copy.put_back(space, files)? {
                hide(&self.views, space, areas, copy.watched.file(), range)?;
            }
        }
        Ok(())
    }

    /// ファイルの変わった所を写しへ読み直し、使われなくなった写しを手放す。ファイルの層か番地の表を変えた後に必ず呼ぶ。
    ///
    /// # 契約
    /// - 後: 写しは今のファイルと同じで、ファイルの終わりより先のページはどの番地にも置いていない @test(memory_answers_as_macos_did)
    pub(crate) fn follow<R: Region, S: Store>(&mut self, space: &mut Space<R>, areas: &Areas, files: &mut Files<S>) -> Result<(), Abort> {
        self.views.retain(|view| areas.as_slice().iter().any(|area| area.kind == Kind::Shown(view.number)));
        let mut kept = Vec::new();
        for mut copy in std::mem::take(&mut self.copies) {
            let file = copy.watched.file();
            if self.views.iter().any(|view| view.file == file) {
                self.refresh(space, areas, files, &mut copy)?;
                kept.push(copy);
                continue;
            }
            copy.put_back(space, files)?;
            for shared in copy.chunks.into_values() {
                space.release(shared)?;
            }
            files.unwatch(copy.watched).map_err(stopped)?;
        }
        self.copies = kept;
        Ok(())
    }

    /// `copy` の、ファイルの変わった所を読み直す。
    fn refresh<R: Region, S: Store>(&self, space: &mut Space<R>, areas: &Areas, files: &mut Files<S>, copy: &mut Copy) -> Result<(), Abort> {
        let Some(changed) = files.changes(&copy.watched) else { return Ok(()) };
        let file = copy.watched.file();
        let end = shown_end(files.length(file).map_err(stopped)?)?;
        if changed.end > end {
            hide(&self.views, space, areas, file, end..shown_end(changed.end)?)?;
        }
        for (_, shared) in copy.chunks.split_off(&end.checked_next_multiple_of(CHUNK).ok_or(fault("ファイルが長すぎる"))?) {
            space.release(shared)?;
        }
        for (base, shared) in copy.chunks.range(chunk_of(changed.start)..) {
            let range = changed.start.max(*base)..changed.end.min(base.saturating_add(CHUNK));
            if !range.is_empty() {
                read_over(space, files, file, shared, *base, range)?;
            }
        }
        Ok(())
    }
}

/// どの対応づけでも、ファイル `file` の `range` を番地から外す。
#[flux_rs::spec(fn<R>(&[View], &mut Space<R>, &Areas, FileId, Range<u64>) -> Result<(), Abort>)]
fn hide<R: Region>(views: &[View], space: &mut Space<R>, areas: &Areas, file: FileId, range: Range<u64>) -> Result<(), Abort> {
    for area in areas.as_slice() {
        let Some(view) = views.iter().find(|view| view.file == file && area.kind == Kind::Shown(view.number)) else { continue };
        let Range { start, end } = part(area, view, &range);
        if start < end {
            space.unmap(view.origin.wrapping_add(start), view.origin.wrapping_add(end))?.map_err(Abort::Limit)?;
        }
    }
    Ok(())
}

/// ファイルの `range` のうち、範囲 `area` に見えている所。
fn part(area: &Area, view: &View, range: &Range<u64>) -> Range<u64> {
    let first = area.start.wrapping_sub(view.origin);
    first.max(range.start)..first.saturating_add(area.end.saturating_sub(area.start)).min(range.end)
}

/// `taken` に無い、最も小さい番号。
///
/// # 契約
/// - 後: どの `taken` とも違う @test(numbers_are_the_first_free)
pub(crate) fn unused(taken: impl Iterator<Item = u32>) -> Result<u32, sake_files::Failure> {
    let taken: BTreeSet<u32> = taken.collect();
    (0..=u32::MAX).find(|number| !taken.contains(number)).ok_or(sake_files::Failure::Broken("対応づけの番号が尽きた"))
}

impl<S: Store> Growth for Touching<'_, S> {
    /// 伸ばさない。
    ///
    /// # 契約
    /// - 後: 何も変えず、偽 @test(every_file_ends_as_on_macos)
    #[flux_rs::spec(fn(&Self, &mut Areas, Area, u64) -> bool)]
    fn grow(&self, _: &mut Areas, _: Area, _: u64) -> bool {
        false
    }

    /// ファイルの写しを置く。読むなら周りの区切りを書けないように、書くならそのページだけを `area` の権限で置き、印を付ける。
    ///
    /// # 契約
    /// - 後: ファイルの終わりを含むページまでなら真、それより先なら偽 @test(memory_answers_as_macos_did)
    #[flux_rs::spec(fn<R>(&mut Self, &mut Space<R>, Area, u64, Access) -> Result<bool, Abort>)]
    fn fill<R: Region>(&mut self, space: &mut Space<R>, area: Area, page: u64, access: Access) -> Result<bool, Abort> {
        let view = *self.shares.views.iter().find(|view| area.kind == Kind::Shown(view.number)).ok_or(fault("対応づけの無い共有の範囲"))?;
        let copy = self.shares.copies.iter_mut().find(|copy| copy.watched.file() == view.file).ok_or(fault("写しの無い共有の範囲"))?;
        let end = shown_end(self.files.length(view.file).map_err(stopped)?)?;
        let at = page.wrapping_sub(view.origin);
        if at >= end {
            return Ok(false);
        }
        let base = chunk_of(at);
        let (range, prot) = if access == Access::Write {
            (at..at.saturating_add(PAGE_BYTES), area.prot)
        } else {
            (part(&area, &view, &(base..base.saturating_add(CHUNK).min(end))), granting(true, false, area.prot.allows(Access::Execute)))
        };
        let shared = copy.chunk(space, self.files, base)?;
        let (first, last) = (view.origin.wrapping_add(range.start), view.origin.wrapping_add(range.end));
        space.unmap(first, last)?.map_err(Abort::Limit)?;
        space.place_shared(first, last, prot, shared, range.start.saturating_sub(base))?.map_err(Abort::Limit)?;
        if access == Access::Write {
            copy.dirty.insert(at);
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use proptest::prelude::*;

    use super::unused;

    proptest! {
        /// 選ぶ番号は使われておらず、それより小さい番号は全て使われている。
        #[test]
        fn numbers_are_the_first_free(taken in prop::collection::btree_set(0..16_u32, 0..16)) {
            let number = unused(taken.iter().copied()).unwrap();
            let below: BTreeSet<u32> = (0..number).collect();
            prop_assert!(!taken.contains(&number) && below.is_subset(&taken));
        }
    }
}
