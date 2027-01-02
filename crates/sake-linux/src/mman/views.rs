//! ファイルを映す `MAP_SHARED` の所。内容は全てのプロセスで一つで、触れた所に置く。書ける所は初め書けないように置き、
//! 書いたページを覚えて、[`crate::pagecache::PageCache`] がファイルへ戻す。

use super::smaps::asked_marks;
use std::ops::Range;

use kome::{Access, Prot};
use sake_linux_core::maps::Backing;
use sake_guestmem::region::Region;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::{BTreeMap, BTreeSet};
use sake_process::abort::Abort;
use sake_process::areas::{Area, Kind, SharedObject, View};
use sake_process::space::{Allowed, Object, PAGE_BYTES, Space, Window, granting, page_up};

use super::{Failure, FileMap, MAP_ANONYMOUS, ProcessMemory, no_memory};

/// 書いたページ。ファイルの内容を持つものの番号と、その中の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Written {
    pub(crate) object: u32,
    pub(crate) offset: u64,
}

/// 一つのプロセスの、ファイルを映す所の様子。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Views {
    /// 映しているファイルの長さ (内容を持つものの番号ごと)。
    pub(super) lengths: BTreeMap<u32, u64>,
    /// 書けるようにしてあるページの番地。
    dirty: BTreeSet<u64>,
}

/// 書いたページを取り出した後の、書けるようにしたページ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Opened {
    /// 書く命令がまだ終わっていないかもしれないので、書けるままにする。
    Kept,
    /// 書けないように戻し、次の書き込みでまた覚える。
    Closed,
}

/// `prot` から書く権限を除いた権限。
const fn unwritable(prot: Prot) -> Prot {
    granting(Allowed { read: prot.allows(Access::Read), write: false, execute: prot.allows(Access::Execute) })
}

/// `area` がファイルを映す所なら、その対応。
const fn view(area: &Area) -> Option<View> {
    match area.kind {
        Kind::Shared(SharedObject::File(view)) => Some(view),
        Kind::Private | Kind::Unreserved | Kind::Stack | Kind::Object(_) | Kind::Shared(SharedObject::Anonymous { .. } | SharedObject::Segment(_) | SharedObject::Queue(_)) | Kind::Absent(_) | Kind::Shown(_) | Kind::Kernel(_) => None,
    }
}

impl Views {
    /// ファイルを映す範囲 `area` の、触れたページ `page` に内容を置き、`access` を許されるようにする。
    /// ファイルの終わりより後のページなら偽 (SIGBUS)。
    ///
    /// # 契約
    /// - 拒む: kome の失敗と資源の上限なら `Abort`
    /// - 後: 書くために触れたページは覚える @test(file_mappings_match_linux)
    pub(super) fn fill<R: Region>(&mut self, space: &mut Space<R>, area: Area, page: u64, access: Access) -> Result<bool, Abort> {
        let Some(View { object, base, .. }) = view(&area) else { return Ok(false) };
        if self.past(area, page) {
            return Ok(false);
        }
        if !space.read(page, &mut [0])? {
            let end = base.wrapping_add(page_up(self.length(object)));
            let window = Window { object: Object::File(object), base, within: area.start..area.end.min(end) };
            if !space.place_sparse(&window, page, unwritable(area.prot))? {
                return Ok(false);
            }
        }
        if access == Access::Write {
            space.protect(&(page..page.saturating_add(PAGE_BYTES)), area.prot)?.map_err(Abort::Limit)?;
            self.dirty.insert(page);
        }
        Ok(true)
    }

    /// ファイルを映す範囲 `area` のページ `page` が、ファイルの終わりより後か。
    fn past(&self, area: Area, page: u64) -> bool {
        view(&area).is_some_and(|View { object, base, .. }| page.wrapping_sub(base) >= page_up(self.length(object)))
    }

    fn length(&self, object: u32) -> u64 {
        self.lengths.get(&object).copied().absent(Absent::NotFound, 0)
    }
}

/// 映すファイルの内容。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shared {
    pub(crate) object: u32,
    pub(crate) length: u64,
    /// 書けるように開いた記述子で対応づける。
    pub(crate) writable: bool,
}

impl<R: Region> ProcessMemory<'_, R> {
    /// `request` の所に、ファイルの内容 `shared` を映す。
    ///
    /// # 契約
    /// - 拒む: 長さと番地と権限は [`ProcessMemory::map`] と同じ
    /// - 後: 置いた番地 @test(file_mappings_match_linux)
    pub(crate) fn map_view(&mut self, request: FileMap, file: Option<u32>, Shared { object, length, writable }: Shared) -> Result<u64, Failure> {
        let FileMap { at, len, bits, flags, offset, .. } = request;
        // 場所と権限の決まりは、分け合う無名の対応づけと同じ。
        let start = self.map(at, len, bits, flags | MAP_ANONYMOUS, None)?;
        if start > super::ERRORS {
            return Ok(start);
        }
        let end = start.saturating_add(page_up(len));
        let prot = self.asked(bits);
        self.remove(start, end)?;
        let kind = Kind::Shared(SharedObject::File(View { object, base: start.wrapping_sub(offset), writable }));
        self.layout.areas.insert(Area { start, end, prot, kind, locked: false, marks: asked_marks(flags) });
        self.layout.views.lengths.insert(object, length);
        if let Some(file) = file {
            self.layout.backings.set(&(start..end), Backing { file, offset });
        }
        Ok(start)
    }

    /// 置いてある `range` のうち、ファイルを映す所を、書けないようにする。書くときに覚え直す。
    ///
    /// # 契約
    /// - 拒む: kome の失敗か資源の上限なら `Failure`
    /// - 後: 映す所への次の書き込みは覚える @test(file_mappings_match_linux)
    pub(super) fn guard_views(&mut self, range: &Range<u64>) -> Result<(), Failure> {
        for area in self.layout.areas.as_slice() {
            let held = area.start.max(range.start)..area.end.min(range.end);
            if view(area).is_some() && held.start < held.end {
                self.space.protect(&held, unwritable(area.prot))?.map_err(no_memory)?;
            }
        }
        Ok(())
    }

    /// 書けるようにしてあるページを取り出す。`after` が [`Opened::Closed`] なら、書けないように戻して忘れる。
    ///
    /// # 契約
    /// - 拒む: kome の失敗か資源の上限なら `Failure`
    /// - 後: 取り出したページに書いた内容は、全て取り出した中にある @test(file_mappings_match_linux)
    pub(crate) fn take_written(&mut self, written: &mut Vec<Written>, after: Opened) -> Result<(), Failure> {
        let pages: Vec<u64> = self.layout.views.dirty.iter().copied().collect();
        for page in pages {
            if after == Opened::Closed {
                self.layout.views.dirty.remove(&page);
            }
            let Some(area) = self.layout.areas.at_or_above(page).filter(|area| area.start <= page) else { continue };
            let Some(View { object, base, .. }) = view(&area) else { continue };
            written.push(Written { object, offset: page.wrapping_sub(base) });
            if after == Opened::Closed {
                self.guard_views(&(page..page.saturating_add(PAGE_BYTES)))?;
            }
        }
        Ok(())
    }

    /// ファイルの長さが変わった所は、内容を置き直す (次に触れたときに置く)。
    ///
    /// # 契約
    /// - 拒む: kome の失敗か資源の上限なら `Failure`
    /// - 後: ページの数の変わったファイルを映す所に、置いた内容は無い @test(file_mappings_match_linux)
    pub(crate) fn resize_views(&mut self, object: u32, length: u64) -> Result<(), Failure> {
        let Some(held) = self.layout.views.lengths.get_mut(&object) else { return Ok(()) };
        let before = std::mem::replace(held, length);
        if page_up(before) == page_up(length) {
            return Ok(());
        }
        for area in self.layout.areas.as_slice() {
            if view(area).is_some_and(|view| view.object == object) {
                self.space.unmap(&(area.start..area.end))?.map_err(no_memory)?;
            }
        }
        Ok(())
    }

    /// `at` への `access` の失敗が、映すファイルの終わりより後のページに触れたものか。
    pub(super) fn past_view(&self, at: u64, access: Access) -> bool {
        self.layout.areas.at_or_above(at).is_some_and(|area| area.start <= at && area.prot.allows(access) && self.layout.views.past(area, at))
    }
}

impl super::Layout {
    /// 映しているファイルの内容を持つものの番号。
    pub(crate) fn viewed(&self) -> impl Iterator<Item = u32> + '_ {
        self.areas.as_slice().iter().filter_map(|area| view(area).map(|view| view.object))
    }

    /// `range` を書けるようにするとき、初めに当たる、書けないように開いたファイルを映す番地。
    pub(super) fn read_only_view(&self, range: &Range<u64>, prot: Prot) -> Option<u64> {
        if !prot.allows(Access::Write) {
            return None;
        }
        for area in self.areas.as_slice() {
            if view(area).is_some_and(|view| !view.writable) && area.start < range.end && range.start < area.end {
                return Some(area.start.max(range.start));
            }
        }
        None
    }
}
