//! 一緒に読み込まれる DLL (決まりは [`sake_kernel32_core::ledger`]): 表の DLL を読み込むか、決まった動作をした後に、Windows で読み込まれている DLL の集まり。
//!
//! 808 で、DLL を一つだけ読み込む新しいプロセスと、動作の一つずつの新しいプロセスの EnumProcessModules を測った
//! (docs/measured/psapi.md)。幾つも読み込んだプロセスの集まりは、それぞれの集まりの和だった。

use sake_kernel32_core::ledger::closures::FIRST;
pub use sake_kernel32_core::ledger::deeds::{Deed, Deeds};
use sake_kernel32_core::ledger::left::{Left, named_rule};
use sake_kernel32_core::ledger::names::module_stem;
use sake_kernel32_core::ledger::present::Present;
use sake_ordered::BTreeSet;

use crate::end::End;
use crate::win::api::{Dll, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::step::{Halt, stopped};
use crate::win::{Env, WinError, Windows};

mod rules;

/// 表の行の、終わりに書いた動作の印 (書かなければ何もしていない)。
#[macro_export]
macro_rules! deeds {
    () => { $crate::win::companions::Deeds::NONE };
    ($deed:ident) => { $crate::win::companions::Deeds::of($crate::win::companions::Deed::$deed) };
}

pub use deeds;

/// 表の DLL `stem` を初めて読み込むと最後のエラーに残る値の決まり。
pub(in crate::win) fn left_rule(stem: &str) -> Option<Left> {
    Dll::named(stem).map(rules::rule).or_else(|| named_rule(stem))
}

impl Windows {
    /// プロセスに読み込まれている、互換層が作る DLL の集まり。
    ///
    /// # 契約
    /// - 後: 読み込んだ表の DLL の台帳と、した動作の跡を合わせたもの @test(sake::guests procmods::the_default_host_matches_windows)
    pub(in crate::win) const fn present(&self) -> Present<'_> {
        self.own.kernel32.ledger.after(self.core.deeds)
    }

    /// プロセスに読み込まれている、実行ファイルでない DLL の名前 (".dll" を外した小文字)。
    ///
    /// # 契約
    /// - 拒む: [`Present::all`] の拒むもの
    /// - 後: [`Present::all`] に、読み込んだゲストの DLL を足したもの @test(sake::guests procmods::the_default_host_matches_windows)
    pub(in crate::win) fn present_modules(&self) -> Result<BTreeSet<String>, Kernel32Case> {
        self.present().all(self.core.modules.iter().map(|module| module_stem(&module.name)))
    }

    /// 表の DLL `stem` が読み込まれているか (読み込まれた DLL や動作が一緒に読み込んだものも)。
    ///
    /// # 契約
    /// - 後: [`Present::has`] @test(sake::guests dwmods::the_default_host_matches_windows)
    #[must_use]
    pub fn table_present(&self, stem: &str) -> bool {
        self.present().has(stem)
    }

    /// 読み込まれている DLL `stem` のハンドル (表の DLL も一緒に読み込まれた DLL も、初めてならページを置く)。
    ///
    /// # 契約
    /// - 前: `stem` は [`Windows::present_modules`] の名前 @caller
    /// - 拒む: ページを置けなければ `Resource` の失敗
    /// - 後: ゲストの DLL はその基底、他はその名前にいつも同じページ @test(sake::guests procmods::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut Env, &str) -> Result<u32, End>)]
    pub(in crate::win) fn present_handle(&mut self, env: &mut Env<'_>, stem: &str) -> Result<u32, End> {
        for module in self.core.modules.iter() {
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

    /// まだ読み込まれていない表の DLL `stem` を名前で読み込むと、最後のエラーに書かれる値 (読み込んだと数える前に尋ねる)。
    ///
    /// # 契約
    /// - 拒む: [`Present::left_by_load`] の拒むものは `api` の `Unsupported`
    /// - 後: 書く値、変えないなら `None` @test(sake::guests loadpairs::the_default_host_matches_windows) @test(sake::guests richedit::the_default_host_matches_windows)
    pub(in crate::win) fn left_by_load(&self, api: &'static str, stem: &str) -> Result<Option<WinError>, End> {
        self.present().left_by_load(stem, left_rule(stem)).map_err(|case| unsupported(api, case))
    }

    /// 関数 `api` が動作 `deed` で遅れて DLL を読み込む。答えは、そのうち `stem` の初期化が最後のエラーに書く値。
    ///
    /// # 契約
    /// - 拒む: [`Windows::left_by_load`] の拒むもの
    /// - 後: `stem` が先に読み込まれていれば `None`、他は [`Windows::left_by_load`] の値。`deed` をしたことになり、次からは `None` @test(sake::guests delaymods::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &str, &str, Deed) -> Result<Option<WinError>, End>)]
    pub fn load_late(&mut self, api: &'static str, stem: &str, deed: Deed) -> Result<Option<WinError>, End> {
        let left = self.left_by_load(api, stem)?;
        self.core.deeds.mark(deed);
        Ok(left)
    }
}
