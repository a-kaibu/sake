//! 像の写像 (`SEC_IMAGE`) の見え方。読み込んだイメージと同じように、節の権限のページを書くまでの写しで置く。

use sake_kernel32_core::memory::space::{Allocation, Origin};
use sake_kernel32_core::sync::SectionKey;

use super::{PAGE_EXECUTE_WRITECOPY, RECORDING};
use crate::copies::unwritten;
use crate::end::{End, Unsupported};
use crate::load::{Pages, map_pages};
use crate::pe::PageRights;
use crate::win::cases::Kernel32Case;
use crate::win::error::WinError;
use crate::win::{Env, Windows, state};

impl Windows {
    /// 像の写像 `section` の見え方を置く。`base` が 0 なら、空いていれば像の基底へ、塞がっていれば利用者の範囲の空きへ置く
    /// (中身は像の基底へ再配置したまま。guest/imageview.golden の second_*)。
    ///
    /// # Errors
    /// 写像の一部と先頭を指定した見え方は測っていない。kome の失敗。
    pub(in crate::win) fn map_image_view(&mut self, env: &mut Env<'_>, api: &'static str, (section, offset, len): (SectionKey, u32, u32), base: u32) -> Result<Result<u32, WinError>, End> {
        let shown = self.own.kernel32.mappings.get(section).ok_or(state("見え方の写像が無い"))?;
        let backing = shown.backing;
        let image = shown.image.as_ref().ok_or(state("像の写像でない"))?;
        let (preferred, pages) = (image.base, image.pages.iter().map(|page| page.map(PageRights::prot)).collect::<Vec<_>>());
        if offset != 0 || len != shown.len || base != 0 {
            return Err(End::Unsupported(Unsupported::Api { api, case: Kernel32Case::UnmeasuredViewSpan.into() }));
        }
        let range = crate::guest::Va::new(preferred).range(u64::from(len)).ok_or(state("長さ 0 の像"))?;
        let busy = env.kernel.next_mapping(self.core.process, range.start())?.is_some_and(|mapping| mapping.range().overlaps(range));
        let base = if busy {
            match self.with_vm(env, api, |vm| vm.find_user(len))? {
                Some(found) => found,
                None => return Ok(Err(WinError::NOT_ENOUGH_MEMORY)),
            }
        } else {
            preferred
        };
        let copies = unwritten(&pages);
        map_pages(env, &RECORDING, self.core.process, Pages { base, backing, pages: &pages }, copies)?;
        self.record_view(section, base, Allocation { len, protect: PAGE_EXECUTE_WRITECOPY, origin: Origin::ImageView(section) })
    }

    /// `base` の見え方を確保として記録し、写像 `section` の見え方を数えて `base` を返す。
    ///
    /// # Errors
    /// 写像が無いか、見え方の数が尽きた。
    pub(super) fn record_view(&mut self, section: SectionKey, base: u32, allocation: Allocation) -> Result<Result<u32, WinError>, End> {
        self.own.kernel32.space.allocations.insert(base, allocation);
        let counted = self.own.kernel32.mappings.get_mut(section).ok_or(state("見え方の写像が無い"))?;
        counted.views = counted.views.checked_add(1).ok_or(state("写像の見え方の数"))?;
        Ok(Ok(base))
    }
}
