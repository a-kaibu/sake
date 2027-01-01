//! 後からの読み込み (kernel32 の `LoadLibraryA`・`LoadLibraryExA`・`FreeLibrary`・`GetProcAddress`・
//! `DisableThreadLibraryCalls`)。
//!
//! 互換層が関数の表で作る DLL (ddraw など) はゲストのメモリに像が無いので、一つずつ 0 で埋めた
//! 一ページを置いて、その先頭をモジュールのハンドルにする。import に書かれたか、`LoadLibraryA` で
//! 読み込まれて `FreeLibrary` で全て放されていない表の DLL は読み込んだものとし、`GetModuleHandleA`
//! もそのハンドルを返す。全て放された表の DLL は読み込んでいない (NULL と ERROR_MOD_NOT_FOUND)。
//! 表の DLL の `GetProcAddress` は、Windows の DLL が export する名前 (guest/exports*.golden) なら表の関数か
//! 呼ばれたら止まる入口を返し、export しない名前は NULL と ERROR_PROC_NOT_FOUND。ゲストの DLL (実行ファイルと同じ所の DLL と sake の C のランタイム)
//! は読み込んだものだけを扱い、export の表を引く (guest/dynamic.golden)。
//! `LoadLibraryExA` の LOAD_LIBRARY_AS_DATAFILE は、無いファイル (Delphi・C++Builder の実行時が探す
//! 言語の資源の DLL「<実行ファイル>.JPN」) を ERROR_FILE_NOT_FOUND で断る (guest/loadex.golden)。
//! `LoadLibraryExW` は、Windows で測った名前 (API の集まりの名前 api-ms-win-*・ext-ms-win-* と、その行き先の DLL) を
//! 測った行き先の DLL (kernelbase・kernel.appcore・combase を含む) として読み込み、行き先が初めて読み込まれた
//! ときの最後のエラーも測ったとおりにする (guest/loadexw.golden・guest/winrtinit.golden)。

use sake_kernel32_core::ledger::names::{compared, module_stem};
use sake_kernel32_core::ledger::present::{Entry, STAYS};
use sake_winapi::args::Hinstance;

use crate::win::{Env, Windows};
use crate::end::End;

impl Windows {
    /// import に書かれた表の DLL を覚える。
    ///
    /// # 契約
    /// - 後: 互換層が作る DLL `module` は (表に関数が一つも無くても) 読み込んだものになる。Windows は import した DLL を
    ///   全て読み込むので、GetModuleHandleA がハンドルを返す (guest/delphiapp.golden の module.comctl32・module.ole32)。決まりは [`sake_kernel32_core::ledger::Ledger::import`] @test(sake::guests dynamic::the_default_host_matches_windows) @test(sake::guests delphiapp::the_default_host_matches_windows)
    pub(in crate::win) fn imported_table(&mut self, module: &str) {
        self.own.kernel32.ledger.import(module_stem(&compared(module)));
    }

    /// 表の DLL `stem` を import したか読み込んだままか (ページは置かない)。
    ///
    /// # 契約
    /// - 後: import に書かれたか、読み込まれたままなら真 @test(sake::guests dialog::the_default_host_matches_windows)
    #[must_use]
    pub fn table_loaded(&self, stem: &str) -> bool {
        self.own.kernel32.ledger.loaded(stem)
    }

    /// 読み込んだ表の DLL のハンドル (初めてならページを置く)。読み込んでいなければ `None`。
    ///
    /// # 契約
    /// - 前: `stem` は互換層が作る DLL の名前 @caller
    /// - 拒む: ページを置けなければ `Resource` の失敗
    /// - 後: import に書かれたか、読み込まれたままなら、その DLL のハンドル @test(sake::guests dynamic::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut Env, &str) -> Result<Option<u32>, End>)]
    pub(in crate::win) fn table_handle(&mut self, env: &mut Env<'_>, stem: &str) -> Result<Option<u32>, End> {
        if !self.table_loaded(stem) {
            return Ok(None);
        }
        self.table_page(env, stem).map(Some)
    }

    /// 表の DLL `stem` のページ (初めてなら置く。読み込んだ数は変えない)。
    ///
    /// # 契約
    /// - 前: `stem` は読み込まれている DLL (表の DLL か、それと一緒に読み込まれた DLL) の名前 @caller
    /// - 拒む: ページを置けなければ `Resource` の失敗
    /// - 後: その名前にいつも同じページ @test(sake::guests dynamic::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut Env, &str) -> Result<u32, End>)]
    pub(in crate::win) fn table_page(&mut self, env: &mut Env<'_>, stem: &str) -> Result<u32, End> {
        if let Some(base) = self.own.kernel32.ledger.page(stem) {
            return Ok(base.0);
        }
        let page = self.place_table_header(env)?.map_err(End::Limit)?.get();
        self.own.kernel32.ledger.place(stem, Hinstance(page));
        Ok(page)
    }

    /// 基底 `base` のモジュール (実行ファイルか読み込んだ DLL) の、Windows が覚えているパス (ANSI) と参照の数。
    ///
    /// # 契約
    /// - 拒む: そのパスを測っていない表の DLL か、`base` のモジュールが無ければ `None`
    /// - 後: 実行ファイルと放さない DLL の数は [`STAYS`]、読み込んだゲストの DLL は読み込んだ数、表の DLL は [`sake_kernel32_core::ledger::present::Present::entry`] @test(sake::guests toolmod::the_default_host_matches_windows)
    pub(in crate::win) fn module_entry(&self, base: u32) -> Option<(&[u8], u32)> {
        if base == self.core.image_base {
            return Some((self.module_path(base)?, STAYS));
        }
        if let Some(module) = self.core.modules.iter().find(|module| module.base == base) {
            return Some((module.path.as_bytes(), if module.pinned { STAYS } else { module.loads }));
        }
        let Entry { path, usage } = self.present().entry(Hinstance(base))?;
        Some((path.as_bytes(), usage))
    }
}

pub mod leave;
pub(in crate::win) mod lock;
pub mod plug;
pub(in crate::win) use self::plug::{Loader, resumed, returned, settled};

#[cfg(kani)]
mod proofs;
