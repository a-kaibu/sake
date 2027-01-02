//! 写像の処理 ([`sake_kernel32_core::mapping`]) の触る所を、実行の文脈で与える。

use sake_kernel32_core::memory::regions::Region;
use kome::BackingId;
use sake_geom::Span;
use sake_kernel32_core::mapping::{Facts, FileFacts, New, Sections};
use sake_kernel32_core::memory::space::View;
use sake_kernel32_core::memory::views::view_flushes;
use sake_kernel32_core::sync::SectionKey;
use sake_winapi::step::{Answer, Halt};

use super::release;
use crate::end::{Broken, or_limit};
use crate::guest::Va;
use crate::host::FoldedPath;
use crate::win::ctx::{Ctx, DllState};
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::Kernel32;
use crate::win::step::stopped;

/// 写像の表が食い違った (内部の障害)。
const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 写像の関数の触る所。
#[must_use]
pub fn sections<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Sections {
    ctx
}

impl Sections for Ctx<'_, '_, Kernel32> {
    fn facts(&self, key: SectionKey) -> Option<Facts> {
        self.dll().mappings.get(key).map(|section| Facts { protect: section.protect, len: section.len, backed: section.file.is_some() })
    }

    fn file(&mut self, handle: Handle) -> Option<FileFacts> {
        let Some(Object::File(key)) = self.core().handles.get(handle) else { return None };
        let length = self.core().files.length(key)?;
        let open = self.core().files.get(key)?;
        Some(FileFacts { readable: open.readable(), writable: open.writable(), busy: open.busy(), length })
    }

    fn allot(&mut self, bytes: u32) -> Result<Option<BackingId>, Halt> {
        let process = self.process();
        Ok(self.env().create_shared(process, u64::from(bytes)).map_err(stopped)?.ok())
    }

    fn fill(&mut self, backing: BackingId, offset: u64, bytes: &[u8]) -> bool {
        self.env().write_shared(backing, offset, bytes)
    }

    fn record(&mut self, new: New) -> Result<SectionKey, Halt> {
        let process = self.process();
        self.dll_mut().mappings.insert(new, process, None).map_err(broken)
    }

    fn overwritten(&mut self) -> Result<Vec<(u64, Vec<u8>)>, Halt> {
        let thread = self.thread();
        let read = self.dll_mut().section_reads.get_mut(&thread).ok_or(broken("中身を読んでいないスレッド"))?;
        Ok(core::mem::take(&mut read.writes).into_iter().map(|(offset, data)| (offset, data.bytes().to_vec())).collect())
    }

    fn settled(&mut self, made: Option<SectionKey>) -> Result<(), Halt> {
        let thread = self.thread();
        let read = self.dll_mut().section_reads.remove(&thread).ok_or(broken("中身を読んでいないスレッド"))?;
        if let Some(key) = made {
            self.dll_mut().mappings.get_mut(key).ok_or(broken("作った写像が無い"))?.file = read.path;
        }
        Ok(())
    }

    fn imaged(&mut self, file: &[u8]) -> Result<Answer, Halt> {
        let thread = self.thread();
        let read = self.dll_mut().section_reads.remove(&thread).ok_or(broken("中身を読んでいないスレッド"))?;
        super::image::placed(self, file, read.path)
    }

    fn hold(&mut self, key: SectionKey) -> Result<(), Halt> {
        let process = self.process();
        let section = self.dll().mappings.get(key).ok_or(broken("開く写像が無い"))?;
        if section.holders.contains(&process) {
            return Ok(());
        }
        let backing = section.backing;
        or_limit(self.env().kernel.retain_backing(process, backing)).map_err(stopped)?.map_err(Halt::Exhausted)?;
        self.dll_mut().mappings.get_mut(key).ok_or(broken("開く写像が無い"))?.holders.insert(process);
        Ok(())
    }

    fn handles_closed(&mut self, key: SectionKey) -> Result<(), Halt> {
        match self.dll_mut().mappings.handles_closed(key).map_err(broken)? {
            Some(unused) => {
                let (_, core, env) = self.parts();
                release(env, &mut core.files, unused).map_err(stopped)
            }
            None => Ok(()),
        }
    }

    fn place(&mut self, view: View, Region { base, len }: Region) -> Result<Result<u32, WinError>, Halt> {
        let (win, env) = self.whole();
        win.map_view(env, "MapViewOfFile", view, len, Va::new(base)).map_err(stopped)
    }

    fn unmap(&mut self, addr: u32) -> Result<Result<(), WinError>, Halt> {
        let (win, env) = self.whole();
        win.unmap_view(env, addr).map_err(stopped)
    }

    fn flushes(&mut self, Region { base: start, len }: Region) -> bool {
        view_flushes(&self.dll().space, Span { start, len })
    }
}

/// 記憶域で `from` のファイルを `to` へ移した (`None` なら消した)。写像はファイルに付いていき、置き換わった `to` のファイルの写像は離れる。
///
/// # 契約
/// - 後: `from` を裏にする写像の裏の道筋は `to`。前に `to` を裏にしていた写像 (`from` と違うとき) は中身を保ってファイルから離れる (guest/filemapro.golden の move・replace・delete の still) @test(sake::guests filemapro::the_default_host_matches_windows)
pub fn follow_move(ctx: &mut Ctx<'_, '_, Kernel32>, from: &FoldedPath, to: Option<&FoldedPath>) {
    if let Some(to) = to {
        ctx.parts().1.files.image_moved(from, to);
    }
    let dll = ctx.dll_mut();
    for section in dll.mappings.sections.values_mut() {
        relink(&mut section.file, from, to);
    }
    for read in dll.section_reads.values_mut() {
        relink(&mut read.path, from, to);
    }
}

/// `from` のファイルを `to` へ移した (`None` なら消した) 後の、写像の裏の道筋 `file` を直す。
///
/// # 契約
/// - 後: `from` は `to` に、`from` と違う `to` は `None` (置き換わった) になり、他は変わらない @test(sake::guests filemapro::the_default_host_matches_windows)
fn relink(file: &mut Option<FoldedPath>, from: &FoldedPath, to: Option<&FoldedPath>) {
    if file.as_ref() == Some(from) {
        *file = to.cloned();
    } else if file.as_ref() == to {
        *file = None;
    }
}

/// `path` のディレクトリの下のファイルを裏にする写像があるか。
///
/// # 契約
/// - 後: 裏のファイルの道筋が `path` の下 (`path` そのものは除く) の写像があれば真 @test(sake::guests filemapro::the_default_host_matches_windows)
#[must_use]
pub fn held_below<D: DllState>(ctx: &Ctx<'_, '_, D>, path: &FoldedPath) -> bool {
    let dll = &ctx.view().own.kernel32;
    let backed = dll.mappings.sections.values().filter_map(|section| section.file.as_ref());
    backed.chain(dll.section_reads.values().filter_map(|read| read.path.as_ref())).any(|file| {
        file.parts().len() > path.parts().len() && file.parts().starts_with(path.parts())
    })
}

/// 道筋 `path` のファイルを裏にする写像 (読み込みの途中のものも) のうち最も大きいものの大きさ。
///
/// # 契約
/// - 拒む: そのファイルを裏にする写像が無ければ `None`
/// - 後: 最も大きい写像の大きさ @test(sake::guests filemapro::the_default_host_matches_windows)
#[must_use]
pub fn held<D: DllState>(ctx: &Ctx<'_, '_, D>, path: &FoldedPath) -> Option<u32> {
    let dll = &ctx.view().own.kernel32;
    let mut largest = dll.mappings.largest_on(path);
    for read in dll.section_reads.values() {
        if read.path.as_ref() == Some(path) {
            largest = largest.max(Some(read.len));
        }
    }
    largest
}
