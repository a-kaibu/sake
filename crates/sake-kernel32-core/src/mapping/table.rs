//! 写像の表 (システム全体で一つ): 写像ごとの実体と、それを使うハンドル・見え方・プロセス。
//!
//! 写像は、どのプロセスのハンドルも見え方も無くなるまで生きる (guest/sharemap.golden の kept.*・view.*・orphan.*)。kome の実体は
//! 持つプロセスだけが置けるので、作ったか開いたプロセスがそれぞれ参照を一つ持ち、表から外れるときにまとめて放す。

#[cfg(test)]
mod tests;

use kome::{BackingId, ProcessId};
use sake_ordered::{BTreeMap, BTreeSet};
use sake_pe::PageRights;
use sake_save::Save;

use super::New;
use crate::sync::{SectionKey, SectionProtect};

/// 一つの写像。`F` は裏のファイルの道筋。
#[derive(Debug, Save)]
pub struct Section<F> {
    /// 内容の実体 (ページへ切り上げた大きさ)。
    pub backing: BackingId,
    /// 実体の参照を一つずつ持つプロセス (作ったか開いたプロセス。写像が表から外れるときに放す)。
    pub holders: BTreeSet<ProcessId>,
    /// 写像の大きさ (CreateFileMappingA の大きさ、バイト)。
    pub len: u32,
    /// 写像の権限。
    pub protect: SectionProtect,
    /// SEC_RESERVE で作った (ページは確定するまで予約だけ)。
    pub reserve: bool,
    /// SEC_RESERVE の写像の、確定したページ (写像の中の位置)。
    pub committed: BTreeSet<u32>,
    /// 置いている見え方の数。
    pub views: u32,
    /// ハンドルがまだ開いている。
    handles_open: bool,
    /// 裏のファイルの道筋 (ページファイルの写像は None)。
    pub file: Option<F>,
    /// 像の写像 (SEC_IMAGE) の置き方。
    pub image: Option<ImagePages>,
}

/// 像の写像の置き方。実体はこの基底へ再配置した内容を持つ。
#[derive(Debug, Save)]
pub struct ImagePages {
    /// 再配置した基底 (見え方は、空いていればここへ置く)。
    pub base: u32,
    /// ページごとの権限。`None` のページは予約だけ。
    pub pages: Vec<Option<PageRights>>,
}

/// 表から外した写像の、放すべき実体の参照 。
#[derive(Debug)]
#[must_use]
pub struct Unused {
    /// 外した写像の鍵。
    pub key: SectionKey,
    /// 内容の実体。
    pub backing: BackingId,
    /// 参照を一つずつ持つプロセス。
    pub holders: BTreeSet<ProcessId>,
}

/// 写像の表 (システム全体で一つ)。`F` は裏のファイルの道筋。
#[derive(Debug, Save)]
pub struct Mappings<F> {
    /// 鍵から写像へ。
    pub sections: BTreeMap<SectionKey, Section<F>>,
    /// 次の鍵の番号。
    next: u32,
    /// 像の写像を作ったファイルの基底。同じファイルの像は同じ基底になる (guest/imageview.golden の remapped_same・other_same)。
    pub image_bases: Vec<(F, u32)>,
}

impl<F> Default for Mappings<F> {
    fn default() -> Self {
        Self { sections: BTreeMap::new(), next: 0, image_bases: Vec::new() }
    }
}

impl<F: Eq> Mappings<F> {
    /// 鍵の写像。
    ///
    /// # 契約
    /// - 拒む: 表に無ければ None
    /// - 後: その写像 @test(sake::guests filemap::the_default_host_matches_windows)
    #[must_use]
    pub fn get(&self, key: SectionKey) -> Option<&Section<F>> {
        self.sections.get(&key)
    }

    /// 鍵の写像 (変えるため)。
    ///
    /// # 契約
    /// - 拒む: 表に無ければ None
    /// - 後: その写像 @test(sake::guests filemap2::the_default_host_matches_windows)
    pub fn get_mut(&mut self, key: SectionKey) -> Option<&mut Section<F>> {
        self.sections.get_mut(&key)
    }

    /// 道筋 `path` のファイルの像を前に置いた基底。
    #[must_use]
    pub fn image_base(&self, path: &F) -> Option<u32> {
        self.image_bases.iter().find(|(held, _)| held == path).map(|(_, base)| *base)
    }

    /// 道筋 `path` のファイルの像の基底を覚える (前のものがあれば替える)。
    pub fn remember_base(&mut self, path: F, base: u32) {
        self.image_bases.retain(|(held, _)| *held != path);
        self.image_bases.push((path, base));
    }

    /// 道筋 `path` のファイルを裏にする写像のうち最も大きいものの大きさ。
    ///
    /// # 契約
    /// - 拒む: そのファイルを裏にする写像が無ければ `None`
    /// - 後: 最も大きい写像の大きさ @test(a_section_lives_while_it_is_used) @test(sake::guests filemapro::the_default_host_matches_windows)
    #[must_use]
    pub fn largest_on(&self, path: &F) -> Option<u32> {
        let mut largest = None;
        for section in self.sections.values() {
            if section.file.as_ref() == Some(path) {
                largest = largest.max(Some(section.len));
            }
        }
        largest
    }

    /// 新しい写像を表に入れて鍵を返す。
    ///
    /// # 契約
    /// - 拒む: 鍵の番号が尽きれば 表の食い違いの説明 (何も変えない)
    /// - 後: ハンドルが開いていて見え方の無い写像を、新しい鍵で入れた @test(sake::guests filemap::the_default_host_matches_windows)
    pub fn insert(&mut self, New { backing, len, protect, reserve }: New, holder: ProcessId, file: Option<F>) -> Result<SectionKey, &'static str> {
        let key = SectionKey::new(self.next);
        self.next = self.next.checked_add(1).ok_or("写像の鍵の番号")?;
        self.sections.insert(key, Section { backing, holders: BTreeSet::from([holder]), len, protect, reserve, committed: BTreeSet::new(), views: 0, handles_open: true, file, image: None });
        Ok(key)
    }

    /// 最後のハンドルが閉じたことを覚え、見え方も無ければ写像を表から外して返す (実体の参照は caller が放す)。
    ///
    /// # 契約
    /// - 拒む: 写像が無ければ 表の食い違いの説明
    /// - 後: ハンドルは閉じた。見え方が無ければ表から外した写像 @test(sake::guests filemap::the_default_host_matches_windows)
    pub fn handles_closed(&mut self, key: SectionKey) -> Result<Option<Unused>, &'static str> {
        let section = self.sections.get_mut(&key).ok_or("閉じる写像が無い")?;
        section.handles_open = false;
        Ok(self.drop_unused(key))
    }

    /// 見え方を一つ置いたことを数える。
    ///
    /// # 契約
    /// - 拒む: 写像が無いか見え方の数が尽きれば表の食い違いの説明
    /// - 後: 見え方の数が一つ増える @test(a_view_shows_its_section_until_it_is_removed)
    pub fn view_added(&mut self, key: SectionKey) -> Result<(), &'static str> {
        let section = self.sections.get_mut(&key).ok_or("見え方の写像が無い")?;
        section.views = section.views.checked_add(1).ok_or("写像の見え方の数")?;
        Ok(())
    }

    /// 見え方を一つ外したことを数え、ハンドルも見え方も無ければ写像を表から外して返す。
    ///
    /// # 契約
    /// - 拒む: 写像が無いか見え方の数が 0 なら 表の食い違いの説明
    /// - 後: 見え方の数が一つ減る。ハンドルも見え方も無ければ表から外した写像 @test(a_section_lives_while_it_is_used) @test(sake::guests filemap2::the_default_host_matches_windows)
    pub fn view_removed(&mut self, key: SectionKey) -> Result<Option<Unused>, &'static str> {
        let section = self.sections.get_mut(&key).ok_or("見え方の写像が無い")?;
        section.views = section.views.checked_sub(1).ok_or("写像の見え方の数")?;
        Ok(self.drop_unused(key))
    }

    /// ハンドルも見え方も無い写像を表から外す。
    ///
    /// # 契約
    /// - 拒む: ハンドルか見え方が残れば None (何も変えない)
    /// - 後: ハンドルも見え方も無い写像を表から外し、その写像 @test(sake::guests filemap2::the_default_host_matches_windows)
    fn drop_unused(&mut self, key: SectionKey) -> Option<Unused> {
        let unused = self.sections.get(&key).is_some_and(|section| !section.handles_open && section.views == 0);
        if !unused {
            return None;
        }
        self.sections.remove(&key).map(|section| Unused { key, backing: section.backing, holders: section.holders })
    }
}
