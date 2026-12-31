//! 一緒に読み込まれる DLL: 表の DLL を読み込むか、決まった動作をした後に、Windows で読み込まれている DLL の集まり。
//!
//! 808 で、DLL を一つだけ読み込む新しいプロセスと、動作の一つずつの新しいプロセスの EnumProcessModules を測った
//! (docs/measured/psapi.md)。幾つも読み込んだプロセスの集まりは、それぞれの集まりの和だった。

use sake_kernel32_core::counts::Without;
use sake_save::Save;
use sake_ordered::BTreeSet;

use crate::end::End;
use crate::win::cases::Kernel32Case;
use crate::win::kernel32::dynamic::resident;
use crate::win::kernel32::library::module_stem;
use crate::win::step::{Halt, stopped};
use crate::win::{Env, Windows};
mod closures;
use closures::{CLOSURES, FIRST};
mod deed;
pub use deed::{Deed, Deeds, deeds};

/// 表の DLL `stem` と一緒に読み込まれる DLL。
///
/// # 契約
/// - 拒む: 測っていない DLL は `None`
/// - 後: 測った集まり @test(the_closures_are_sorted_and_name_real_modules)
pub(in crate::win) fn closure(stem: &str) -> Option<&'static [&'static str]> {
    let at = CLOSURES.binary_search_by_key(&stem, |(name, _)| *name).ok()?;
    CLOSURES.get(at).map(|(_, loads)| *loads)
}

impl Windows {
    /// プロセスに読み込まれている、実行ファイルでない DLL の名前 (".dll" を外した小文字)。
    ///
    /// # 契約
    /// - 拒む: 読み込んだ表の DLL に、何が一緒に読み込まれるかを測っていないものがあるか、読み込む DLL を測っていない関数を呼んでいれば、その扱わない使い方
    /// - 後: どのプロセスにもある三つと、読み込んだゲストの DLL と、読み込んだ表の DLL と、それぞれと一緒に読み込まれる DLL と、した動作の
    ///   後に読み込まれている DLL の和 @test(sake::guests procmods::the_default_host_matches_windows)
    pub(in crate::win) fn present_modules(&self) -> Result<BTreeSet<String>, Kernel32Case> {
        if self.core.deeds.done(Deed::Unmeasured) {
            return Err(Kernel32Case::ModuleSetUnmeasured);
        }
        let mut present = BTreeSet::new();
        let deeds = self.core.deeds;
        for deed in Deed::ALL {
            if deeds.done(deed) {
                present.extend(deed.loads().iter().map(|name| (*name).to_owned()));
            }
        }
        let asked = self.own.kernel32.loaded_stems();
        for stem in &asked {
            match closure(stem) {
                Some(loads) => present.extend(loads.iter().map(|name| (*name).to_owned())),
                // 動作の後の集まりは、その中の DLL と一緒に読み込まれるものも含む。
                None if resident(stem) || present.contains(*stem) => {}
                None => return Err(Kernel32Case::ModuleSetUnmeasured),
            }
        }
        present.extend(asked.into_iter().map(str::to_owned));
        for module in &self.core.modules {
            present.insert(module_stem(&module.name).to_owned());
        }
        Ok(present)
    }

    /// DLL `stem` が、読み込んだ表の DLL か、それか動作と一緒に読み込まれているか。
    ///
    /// # 契約
    /// - 後: 測った集まりのどれかに `stem` があれば真 @test(sake::guests procmods::the_default_host_matches_windows)
    pub(in crate::win) fn companion(&self, stem: &str) -> bool {
        let deeds = self.core.deeds;
        for deed in Deed::ALL {
            if deeds.done(deed) && deed.loads().contains(&stem) {
                return true;
            }
        }
        for loaded in self.own.kernel32.loaded_stems() {
            if loaded == stem || closure(loaded).is_some_and(|loads| loads.contains(&stem)) {
                return true;
            }
        }
        false
    }

    /// 表の DLL `stem` が読み込まれているか (読み込まれた DLL や動作が一緒に読み込んだものも)。
    ///
    /// # 契約
    /// - 後: [`Windows::table_loaded`] か [`Windows::companion`] なら真 @test(sake::guests dwmods::the_default_host_matches_windows)
    #[must_use]
    pub fn table_present(&self, stem: &str) -> bool {
        self.table_loaded(stem) || self.companion(stem)
    }

    /// 読み込まれている DLL `stem` のハンドル (表の DLL も一緒に読み込まれた DLL も、初めてならページを置く)。
    ///
    /// # 契約
    /// - 前: `stem` は [`Windows::present_modules`] の名前 @caller
    /// - 拒む: ページを置けなければ `Resource` の失敗
    /// - 後: ゲストの DLL はその基底、他はその名前にいつも同じページ @test(sake::guests procmods::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut Env, &str) -> Result<u32, End>)]
    pub(in crate::win) fn present_handle(&mut self, env: &mut Env<'_>, stem: &str) -> Result<u32, End> {
        for module in &self.core.modules {
            if module_stem(&module.name) == stem {
                return Ok(module.base);
            }
        }
        self.table_page(env, stem)
    }

    /// プロセスに読み込まれているモジュールの基底の一覧。
    ///
    /// # 契約
    /// - 拒む: [`Windows::present_modules`] と [`Windows::present_handle`] の拒むもの
    /// - 後: 実行ファイル、[`FIRST`] の三つ、他の [`Windows::present_modules`] の順の、一つずつの基底 @test(sake::guests procmods::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut Env) -> Result<Vec<u32>, Halt>)]
    pub(in crate::win) fn module_bases(&mut self, env: &mut Env<'_>) -> Result<Vec<u32>, Halt> {
        let present = self.present_modules().map_err(|case| Halt::Refused(case.into()))?;
        let mut bases = vec![self.core.image_base];
        for stem in FIRST {
            bases.push(self.present_handle(env, stem).map_err(stopped)?);
        }
        for stem in &present {
            if !FIRST.contains(&stem.as_str()) {
                bases.push(self.present_handle(env, stem).map_err(stopped)?);
            }
        }
        Ok(bases)
    }
}

mod left;
mod loads;

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::{CLOSURES, Deed, closure};

    /// 名前の順に並び、一緒に読み込まれる DLL の集まりは閉じている (その中の測った DLL の集まりも含む)。
    #[test]
    fn the_closures_are_sorted_and_name_real_modules() {
        assert!(CLOSURES.windows(2).all(|pair| matches!(pair, [(before, _), (after, _)] if before < after)));
        for &(name, loads) in CLOSURES {
            assert!(loads.windows(2).all(|pair| matches!(pair, [before, after] if before < after)), "{name}");
            assert_eq!(closure(name), Some(loads));
        }
        for deed in Deed::ALL {
            assert!(deed.loads().windows(2).all(|pair| matches!(pair, [before, after] if before < after)), "{deed:?}");
        }
    }
}
