//! 像の写像 (`SEC_IMAGE`) の見え方。節の権限のマッピングを置き、書ける節は書くまで共有する。

use sake_pe::PageRights;
use sake_winapi::error::WinError;
use sake_winapi::step::Halt;

use super::super::regions::Region;
use super::super::space::{Allocation, Origin, View, broken};
use super::{Source, Views, refused};
use crate::cases::Kernel32Case;
use crate::memory::pages::PAGE;
use crate::sync::ViewKind;

/// 像の確保の時の権限 (`PAGE_EXECUTE_WRITECOPY`)。
const PAGE_EXECUTE_WRITECOPY: u32 = 0x80;

/// 節の権限のページを置く見え方。書ける節は書くまで共有する。
const fn kind_of(rights: PageRights) -> ViewKind {
    match (rights.read, rights.write, rights.execute) {
        (false, false, false) => ViewKind::NoAccess,
        (_, false, false) => ViewKind::Read,
        (_, false, true) => ViewKind::ExecuteRead,
        (_, true, false) => ViewKind::Copy,
        (_, true, true) => ViewKind::ExecuteCopy,
    }
}

impl<F: Eq> Views<'_, F> {
    /// 像の写像の見え方を置く。先頭が 0 なら、空いていれば像の基底へ、塞がっていれば利用者の範囲の空きへ置く
    /// (中身は像の基底へ再配置したまま。guest/imageview.golden の second_*)。
    ///
    /// # Errors
    /// 写像の一部と先頭を指定した見え方は測っていない。kome の失敗。
    pub(super) fn place_image(&mut self, View { section, offset, kind: _ }: View, asked: Region) -> Result<Result<u32, WinError>, Halt> {
        let shown = self.sections.get(section).ok_or(broken("見え方の写像が無い"))?;
        let image = shown.image.as_ref().ok_or(broken("像の写像でない"))?;
        let (backing, preferred, len) = (shown.backing, image.base, shown.len);
        if offset != 0 || asked.len != len || asked.base != 0 {
            return Err(refused(Kernel32Case::UnmeasuredViewSpan));
        }
        let pages: Vec<Option<PageRights>> = image.pages.clone();
        let base = match self.start(Region { base: preferred, len })? {
            Ok(base) => base,
            Err(_) => match self.start(Region { base: 0, len })? {
                Ok(base) => base,
                Err(error) => return Ok(Err(error)),
            },
        };
        let mut at = 0;
        for page in pages {
            let region = Region { base: base.wrapping_add(at), len: PAGE };
            let placed = match page {
                Some(rights) => self.vm.mapper.show(self.process, region, Source { backing, offset: at }, kind_of(rights).prot())?,
                None => self.vm.mapper.reserve(region)?,
            };
            if placed.is_err() {
                if at != 0 {
                    self.vm.mapper.give_back(Region { base, len: at })?;
                }
                return Ok(Err(WinError::NOT_ENOUGH_MEMORY));
            }
            at = at.wrapping_add(PAGE);
        }
        self.vm.space.allocations.insert(base, Allocation { len, protect: PAGE_EXECUTE_WRITECOPY, origin: Origin::ImageView(section) });
        self.sections.view_added(section).map_err(broken)?;
        Ok(Ok(base))
    }
}
