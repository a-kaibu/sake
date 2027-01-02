//! プロセスに読み込まれている DLL の集まり: 台帳と、DLL を読み込む動作の跡を合わせたもの。
//!
//! 808 で、DLL を一つだけ読み込む新しいプロセスと、動作の一つずつの新しいプロセスの EnumProcessModules を測った
//! (docs/measured/psapi.md)。幾つも読み込んだプロセスの集まりは、それぞれの集まりの和だった。

use sake_ordered::BTreeSet;
use sake_winapi::args::Hinstance;

use super::closures::closure;
use super::deeds::{Deed, Deeds};
use super::left::{Left, Witness, answer};
use super::{Ledger, paths, together};
use crate::cases::Kernel32Case;
use crate::error::WinError;
use crate::process::info::TablePath;

/// プロセスの終わりまで放さないモジュールの参照の数 (Toolhelp の GlblcntUsage・ProccntUsage。guest/toolmod.golden)。
pub const STAYS: u32 = 0xFFFF;

/// 読み込まれている DLL の一覧の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry<'a> {
    /// Windows が覚えているパス。
    pub path: &'a str,
    /// 参照の数 ([`STAYS`] は放さない)。
    pub usage: u32,
}

/// 台帳と、した動作から見える、読み込まれている DLL。
#[derive(Clone, Copy, Debug)]
pub struct Present<'a> {
    /// 名前で読み込んだ表の DLL。
    ledger: &'a Ledger,
    /// した動作。
    deeds: Deeds,
}

impl Ledger {
    /// した動作 `deeds` の後に読み込まれている DLL。
    ///
    /// # 契約
    /// - 後: この台帳と `deeds` の [`Present`] @test(companions_are_the_whole_set)
    #[must_use]
    pub const fn after(&self, deeds: Deeds) -> Present<'_> {
        Present { ledger: self, deeds }
    }
}

impl<'a> Present<'a> {
    /// プロセスに読み込まれている、実行ファイルでない DLL の名前 (".dll" を外した小文字)。`guests` は読み込んだゲストの DLL の名前。
    ///
    /// # 契約
    /// - 拒む: 読み込んだ表の DLL に、何が一緒に読み込まれるかを測っていないものがあるか、読み込む DLL を測っていない関数を呼んでいれば、その扱わない使い方
    /// - 後: どのプロセスにもある三つと、読み込んだゲストの DLL と、読み込んだ表の DLL と、それぞれと一緒に読み込まれる DLL と、した動作の
    ///   後に読み込まれている DLL の和 @test(companions_are_the_whole_set) @test(sake::guests procmods::the_default_host_matches_windows)
    pub fn all<'g>(self, guests: impl Iterator<Item = &'g str>) -> Result<BTreeSet<String>, Kernel32Case> {
        if self.deeds.done(Deed::Unmeasured) {
            return Err(Kernel32Case::ModuleSetUnmeasured);
        }
        let mut present = BTreeSet::new();
        for deed in Deed::ALL {
            if self.deeds.done(deed) {
                present.extend(deed.loads().iter().map(|name| (*name).to_owned()));
            }
        }
        let asked = self.ledger.loaded_stems();
        for stem in &asked {
            match closure(stem) {
                Some(loads) => present.extend(loads.iter().map(|name| (*name).to_owned())),
                // 動作の後の集まりは、その中の DLL と一緒に読み込まれるものも含む。
                None if paths::resident(stem) || present.contains(*stem) => {}
                None => return Err(Kernel32Case::ModuleSetUnmeasured),
            }
        }
        present.extend(asked.into_iter().map(str::to_owned));
        present.extend(guests.map(str::to_owned));
        Ok(present)
    }

    /// DLL `stem` が、読み込んだ表の DLL か、それか動作と一緒に読み込まれているか。
    ///
    /// # 契約
    /// - 後: 測った集まりのどれかに `stem` があれば真 @test(companions_are_the_whole_set) @test(sake::guests procmods::the_default_host_matches_windows)
    #[must_use]
    pub fn companion(self, stem: &str) -> bool {
        for deed in Deed::ALL {
            if self.deeds.done(deed) && deed.loads().contains(&stem) {
                return true;
            }
        }
        for loaded in self.ledger.loaded_stems() {
            if loaded == stem || closure(loaded).is_some_and(|loads| loads.contains(&stem)) {
                return true;
            }
        }
        false
    }

    /// 表の DLL `stem` が読み込まれているか (読み込まれた DLL や動作が一緒に読み込んだものも)。
    ///
    /// # 契約
    /// - 後: [`Ledger::loaded`] か [`Present::companion`] なら真 @test(companions_are_the_whole_set) @test(sake::guests dwmods::the_default_host_matches_windows)
    #[must_use]
    pub fn has(self, stem: &str) -> bool {
        self.ledger.loaded(stem) || self.companion(stem)
    }

    /// ハンドル `base` の読み込んだ表の DLL の、Windows が覚えているパス。
    ///
    /// # 契約
    /// - 後: `base` にページを置いた読み込んだ表の DLL があればそのパス (import に書かれた DLL は測っていない)、無ければ表の DLL でない @test(paths_follow_the_way_of_loading) @test(sake::guests loadexw::the_default_host_matches_windows)
    #[must_use]
    pub fn path(self, base: Hinstance) -> TablePath<'a> {
        let Some((stem, row)) = self.ledger.at(base) else { return TablePath::NotTable };
        let known = match (row.held(), &row.path) {
            (true, Some(path)) => Some(path.as_str()),
            (true, None) => None,
            (false, _) if self.companion(stem) => together::brought(self.ledger, stem),
            (false, _) => return TablePath::NotTable,
        };
        match known {
            Some(path) => TablePath::Known(path),
            None => TablePath::Unmeasured,
        }
    }

    /// ハンドル `base` の表の DLL の、Windows が覚えているパスと参照の数。
    ///
    /// # 契約
    /// - 拒む: そのパスを測っていない表の DLL か、`base` の表の DLL が無ければ `None`
    /// - 後: 放さない DLL の数は [`STAYS`]、読み込んだ DLL は読み込んだ数、他の DLL と一緒に読み込まれた DLL は、import に書いた DLL が連れてきたなら [`STAYS`]、実行中に読み込んだ DLL が連れてきたなら 1 (guest/toolmod.golden) @test(paths_follow_the_way_of_loading) @test(sake::guests toolmod::the_default_host_matches_windows)
    #[must_use]
    pub fn entry(self, base: Hinstance) -> Option<Entry<'a>> {
        let (stem, row) = self.ledger.at(base)?;
        if paths::resident(stem) {
            return Some(Entry { path: paths::measured(stem)?, usage: STAYS });
        }
        // 読み込んだ DLL は読み込み方で決まるパス、一緒に読み込まれただけの DLL はそのファイルの測ったパス。
        let path = match self.path(base) {
            TablePath::Known(path) => path,
            TablePath::Unmeasured | TablePath::NotTable if !row.held() => paths::measured(stem)?,
            TablePath::Unmeasured | TablePath::NotTable => return None,
        };
        let usage = if row.pinned || (row.loads == 0 && self.brought_by_import(stem)) { STAYS } else { row.loads.max(1) };
        Some(Entry { path, usage })
    }

    /// 放さない表の DLL のどれかが、DLL `stem` を一緒に読み込んだか。
    fn brought_by_import(self, stem: &str) -> bool {
        for (name, other) in &self.ledger.rows {
            if other.pinned && closure(name).is_some_and(|loads| loads.contains(&stem)) {
                return true;
            }
        }
        false
    }

    /// まだ読み込まれていない表の DLL `stem` を名前で読み込むと、最後のエラーに書かれる値 (読み込んだと数える前に尋ねる)。`rule` は
    /// `stem` の測った決まり方 (表の無いクラスだけの DLL は `None`)。
    ///
    /// # 契約
    /// - 拒む: 値を測っていない DLL と、値を分ける DLL が読み込まれているか分からないプロセスは、その扱わない使い方
    /// - 後: 書く値、変えないなら `None`。もう読み込まれている DLL は変えない。決まり方が無ければ 0 @test(a_present_dll_keeps_the_last_error) @test(sake::guests loadpairs::the_default_host_matches_windows) @test(sake::guests richedit::the_default_host_matches_windows)
    pub fn left_by_load(self, stem: &str, rule: Option<Left>) -> Result<Option<WinError>, Kernel32Case> {
        if self.companion(stem) {
            return Ok(None);
        }
        let Some(rule) = rule else { return Ok(Some(WinError::SUCCESS)) };
        answer(rule, |witness: Witness| match self.companion(witness.stem()) {
            true => Some(true),
            false if self.deeds.done(Deed::Unmeasured) && !witness.by_name_only() => None,
            false => Some(false),
        })
    }
}
