//! 写像の表 (システム全体で一つ): 写像ごとの実体と、それを使うハンドル・見え方・プロセス。
//!
//! 写像は、どのプロセスのハンドルも見え方も無くなるまで生きる (guest/sharemap.golden の kept.*・view.*・orphan.*)。kome の実体は
//! 持つプロセスだけが置けるので、作ったか開いたプロセスがそれぞれ参照を一つ持ち、表から外れるときにまとめて放す。

use sake_save::Save;
use std::collections::{BTreeMap, BTreeSet};

use kome::{BackingId, ProcessId};

use super::{SectionKey, SectionProtect};
use crate::end::End;
use crate::host::FoldedPath;
use crate::win::state;

/// 一つの写像。
#[derive(Debug, Save)]
pub(in crate::win) struct Section {
    /// 内容の実体 (ページへ切り上げた大きさ)。
    #[save(1)]
    pub(in crate::win) backing: BackingId,
    /// 実体の参照を一つずつ持つプロセス (作ったか開いたプロセス。写像が表から外れるときに放す)。
    #[save(2)]
    pub(super) holders: BTreeSet<ProcessId>,
    /// 写像の大きさ (CreateFileMappingA の大きさ、バイト)。
    #[save(3)]
    pub(in crate::win) len: u32,
    /// 写像の権限。
    #[save(4)]
    pub(in crate::win) protect: SectionProtect,
    /// SEC_RESERVE で作った (ページは確定するまで予約だけ)。
    #[save(5)]
    pub(in crate::win) reserve: bool,
    /// SEC_RESERVE の写像の、確定したページ (写像の中の位置)。
    #[save(6)]
    pub(in crate::win) committed: BTreeSet<u32>,
    /// 置いている見え方の数。
    #[save(7)]
    pub(in crate::win) views: u32,
    /// ハンドルがまだ開いている。
    #[save(8)]
    handles_open: bool,
    /// 裏のファイルの道筋 (ページファイルの写像は None)。
    #[save(9)]
    pub(super) file: Option<FoldedPath>,
}

/// 表から外した写像の、放すべき実体の参照 ([`release`] が放す)。
#[derive(Debug)]
#[must_use]
pub(in crate::win) struct Unused {
    /// 内容の実体。
    backing: BackingId,
    /// 参照を一つずつ持つプロセス。
    holders: BTreeSet<ProcessId>,
}

/// 写像の表 (システム全体で一つ)。
#[derive(Debug, Default, Save)]
pub(in crate::win) struct Mappings {
    /// 鍵から写像へ。
    #[save(1)]
    pub(super) sections: BTreeMap<SectionKey, Section>,
    /// 次の鍵の番号。
    #[save(2)]
    next: u32,
}

impl Mappings {
    /// 鍵の写像。
    ///
    /// # 契約
    /// - 拒む: 表に無ければ None
    /// - 後: その写像 @test(sake::guests filemap::the_default_host_matches_windows)
    pub(in crate::win) fn get(&self, key: SectionKey) -> Option<&Section> {
        self.sections.get(&key)
    }

    /// 鍵の写像 (変えるため)。
    ///
    /// # 契約
    /// - 拒む: 表に無ければ None
    /// - 後: その写像 @test(sake::guests filemap2::the_default_host_matches_windows)
    /// - 変える: self.sections
    pub(in crate::win) fn get_mut(&mut self, key: SectionKey) -> Option<&mut Section> {
        self.sections.get_mut(&key)
    }

    /// 道筋 `path` のファイルを裏にする写像のうち最も大きいものの大きさ。
    ///
    /// # 契約
    /// - 拒む: そのファイルを裏にする写像が無ければ `None`
    /// - 後: 最も大きい写像の大きさ @test(sake::guests filemapro::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (選ぶだけ)
    pub(in crate::win) fn largest_on(&self, path: &FoldedPath) -> Option<u32> {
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
    /// - 拒む: 鍵の番号が尽きれば `state` の失敗 (何も変えない)
    /// - 後: ハンドルが開いていて見え方の無い写像を、新しい鍵で入れた @test(sake::guests filemap::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 大きさはどの値でも (写像の大きさを覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, BackingId, ProcessId, u32, SectionProtect, bool, Option<FoldedPath>) -> Result<SectionKey, End>)]
    pub(super) fn insert(&mut self, backing: BackingId, holder: ProcessId, len: u32, protect: SectionProtect, reserve: bool, file: Option<FoldedPath>) -> Result<SectionKey, End> {
        let key = SectionKey(self.next);
        self.next = self.next.checked_add(1).ok_or(state("写像の鍵の番号"))?;
        self.sections.insert(key, Section { backing, holders: BTreeSet::from([holder]), len, protect, reserve, committed: BTreeSet::new(), views: 0, handles_open: true, file });
        Ok(key)
    }

    /// 最後のハンドルが閉じたことを覚え、見え方も無ければ写像を表から外して返す (実体の参照は caller が放す)。
    ///
    /// # 契約
    /// - 拒む: 写像が無ければ `state` の失敗
    /// - 後: ハンドルは閉じた。見え方が無ければ表から外した写像 @test(sake::guests filemap::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(in crate::win) fn handles_closed(&mut self, key: SectionKey) -> Result<Option<Unused>, End> {
        let section = self.sections.get_mut(&key).ok_or(state("閉じる写像が無い"))?;
        section.handles_open = false;
        Ok(self.drop_unused(key))
    }

    /// 見え方を一つ外したことを数え、ハンドルも見え方も無ければ写像を表から外して返す。
    ///
    /// # 契約
    /// - 拒む: 写像が無いか見え方の数が 0 なら `state` の失敗
    /// - 後: 見え方の数が一つ減る。ハンドルも見え方も無ければ表から外した写像 @test(sake::guests filemap2::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(in crate::win) fn view_removed(&mut self, key: SectionKey) -> Result<Option<Unused>, End> {
        let section = self.sections.get_mut(&key).ok_or(state("見え方の写像が無い"))?;
        section.views = section.views.checked_sub(1).ok_or(state("写像の見え方の数"))?;
        Ok(self.drop_unused(key))
    }

    /// ハンドルも見え方も無い写像を表から外す。
    ///
    /// # 契約
    /// - 拒む: ハンドルか見え方が残れば None (何も変えない)
    /// - 後: ハンドルも見え方も無い写像を表から外し、その写像 @test(sake::guests filemap2::the_default_host_matches_windows)
    /// - 変える: self
    fn drop_unused(&mut self, key: SectionKey) -> Option<Unused> {
        let unused = self.sections.get(&key).is_some_and(|section| !section.handles_open && section.views == 0);
        if !unused {
            return None;
        }
        self.sections.remove(&key).map(|section| Unused { backing: section.backing, holders: section.holders })
    }
}

/// 使われなくなった写像の実体の参照を、持つプロセスのうち生きているものから放す (終了したプロセスの参照は kome が放した)。
///
/// # 契約
/// - 拒む: kome が放すのを拒めば `End`
/// - 後: 生きているプロセスの持つ実体の参照を全て放した @test(sake::guests filemap2::the_default_host_matches_windows) @test(sake::guests sharemap::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 途中のプロセスまで放して止まる
pub(in crate::win) fn release(env: &mut crate::win::Env<'_>, unused: Unused) -> Result<(), End> {
    for holder in unused.holders {
        if env.kernel.process_phase(holder) == Ok(kome::ProcessPhase::Alive) {
            env.kernel.release_backing(holder, unused.backing)?;
        }
    }
    Ok(())
}
