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

use crate::win::companions::closure;
use sake_save::Save;
use sake_ordered::BTreeMap;

use crate::win::kernel32::library::{compared, module_stem};
use crate::win::{Env, Windows};
use crate::end::End;

/// 表の DLL 一つの状態。
#[derive(Debug, Default, Save)]
pub struct TableModule {
    /// 置いたページ (ハンドル)。まだ置いていなければ `None`。
    #[save(1)]
    pub base: Option<u32>,
    /// import に書かれたか、一度読み込むと放さない DLL (プロセスの終わりまで読み込んだまま)。
    #[save(2)]
    pub imported: bool,
    /// 名前を GetProcAddress で一度でも引き当てたか ([`forwarding::FORWARDING`] の DLL の最初だけ最後のエラーが変わる)。
    #[save(3)]
    pub resolved: bool,
    /// `LoadLibraryA` の数から `FreeLibrary` の数を引いた数。
    #[save(4)]
    pub loads: u32,
    /// Windows が覚えている DLL のパス (GetModuleFileNameA が書くもの)。読み込むたびに、その読み込み方で決まる。
    /// import に書かれた DLL は測っていないので `None`。
    #[save(5)]
    pub path: Option<String>,
    /// クラスだけの DLL ([`CLASS_DLLS`]) を初めて読み込んだときに使った測った組の位置。
    #[save(6)]
    pub measured_set: Option<paths::SetIndex>,
}

/// 測った組の位置の無い [`TableModule`] の欄 (base・imported・loads・path) を並べた形。大きさを比べるためだけに使う。
type TableModuleWithoutSet = (Option<u32>, bool, u32, Option<String>);

// 表の DLL の状態は起動のときから表に並ぶので、大きくすると全ての実行の確保が増える (bench の起動の alloc_bytes)。
// 測った組の位置は詰め物に収める (どのポインタの幅でも、位置の無い形と同じ大きさ)。
const _: () = assert!(core::mem::size_of::<TableModule>() == core::mem::size_of::<TableModuleWithoutSet>(), "TableModule の測った組の位置が詰め物に収まらない (起動の確保が増える)");

/// 表の DLL: ".dll" を外した小文字の名前から状態へ。
pub type TableModules = BTreeMap<String, TableModule>;

/// 初めの表の DLL: どのプロセスにも読み込まれている DLL を、プロセスの終わりまで読み込んだままのものとして持つ。
///
/// # 契約
/// - 後: [`RESIDENT`] の DLL を import に書かれたものとして持つ表 @test(sake::guests loadexw::the_default_host_matches_windows)
pub(in crate::win) fn resident_modules() -> TableModules {
    RESIDENT.iter().map(|&(stem, path)| (stem.to_owned(), TableModule { base: None, imported: true, resolved: false, loads: 0, path: Some(path.to_owned()), measured_set: None })).collect()
}

impl Windows {
    /// import に書かれた表の DLL を覚える。
    ///
    /// # 契約
    /// - 後: 互換層が作る DLL `module` は (表に関数が一つも無くても) 読み込んだものになる。Windows は import した DLL を
    ///   全て読み込むので、GetModuleHandleA がハンドルを返す (guest/delphiapp.golden の module.comctl32・module.ole32)。[`KEPT`] の DLL が一緒に読み込む DLL も読み込んだものになる @test(sake::guests dynamic::the_default_host_matches_windows) @test(sake::guests delphiapp::the_default_host_matches_windows)
    /// - 変える: self
    pub(in crate::win) fn imported_table(&mut self, module: &str) {
        let stem = module_stem(&compared(module)).to_owned();
        if let Some(&(_, companion, companion_path)) = KEPT.iter().find(|(kept, _, _)| *kept == stem) {
            let other = self.own.kernel32.table_modules.entry(companion.to_owned()).or_default();
            if !other.imported && other.loads == 0 {
                other.path = Some(companion_path.to_owned());
            }
            other.imported = true;
        }
        if brings_user32(&stem) {
            keep_user32(&mut self.own.kernel32.table_modules);
        }
        together::keep_stays(&mut self.own.kernel32.table_modules, &stem);
        forwarding::keep(&mut self.own.kernel32.table_modules, &stem);
        let module = self.own.kernel32.table_modules.entry(stem).or_default();
        module.imported = true;
        module.resolved = true;
    }

    /// 表の DLL `stem` を import したか読み込んだままか (ページは置かない)。
    ///
    /// # 契約
    /// - 後: import に書かれたか、読み込まれたままなら真 @test(sake::guests dialog::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[must_use]
    pub fn table_loaded(&self, stem: &str) -> bool {
        self.own.kernel32.loaded(stem)
    }

    /// 読み込んだ表の DLL のハンドル (初めてならページを置く)。読み込んでいなければ `None`。
    ///
    /// # 契約
    /// - 前: `stem` は互換層が作る DLL の名前 @caller
    /// - 拒む: ページを置けなければ `Resource` の失敗
    /// - 後: import に書かれたか、読み込まれたままなら、その DLL のハンドル @test(sake::guests dynamic::the_default_host_matches_windows)
    /// - 変える: self, env
    /// - 失敗: 変えうる env — ページを置く途中で止まる
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (探すだけ)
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
    /// - 変える: self, env
    /// - 失敗: 変えうる env — ページを置く途中で止まる
    ///
    /// 篩型で絞らない: 返す番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, &str) -> Result<u32, End>)]
    pub(in crate::win) fn table_page(&mut self, env: &mut Env<'_>, stem: &str) -> Result<u32, End> {
        if let Some(base) = self.own.kernel32.table_modules.get(stem).and_then(|module| module.base) {
            return Ok(base);
        }
        let page = self.place_table_header(env)?.map_err(End::Limit)?.get();
        self.own.kernel32.table_modules.entry(stem.to_owned()).or_default().base = Some(page);
        Ok(page)
    }

    /// ハンドル `base` の表の DLL の名前。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: `base` にページを置いた表の DLL の名前、無ければ `None` @test(sake::guests dynamic::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    pub(in crate::win) fn table_named(&self, base: u32) -> Option<String> {
        self.own.kernel32.table_modules.iter().find(|(_, module)| module.base == Some(base)).map(|(stem, _)| stem.clone())
    }

    /// ハンドル `base` の読み込んだ表の DLL の、Windows が覚えているパス。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: `base` にページを置いた読み込んだ表の DLL があればそのパス (import に書かれた DLL は測っていない)、無ければ表の DLL でない @test(sake::guests loadexw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    pub(in crate::win) fn table_path(&self, base: u32) -> TablePath<'_> {
        match self.own.kernel32.table_modules.iter().find(|(_, module)| module.base == Some(base)) {
            Some((_, TableModule { path: Some(path), imported, loads, .. })) if *imported || *loads != 0 => TablePath::Known(path),
            Some((stem, _)) if !self.table_loaded(stem) && self.companion(stem) => match together::brought(&self.own.kernel32.table_modules, stem) {
                Some(path) => TablePath::Known(path),
                None => TablePath::Unmeasured,
            },
            Some((_, module)) if module.imported || module.loads != 0 => TablePath::Unmeasured,
            Some(_) | None => TablePath::NotTable,
        }
    }
}


/// プロセスの終わりまで放さないモジュールの参照の数 (Toolhelp の GlblcntUsage・ProccntUsage。guest/toolmod.golden)。
const STAYS: u32 = 0xFFFF;

impl Windows {
    /// 基底 `base` のモジュール (実行ファイルか読み込んだ DLL) の、Windows が覚えているパス (ANSI) と参照の数。
    ///
    /// # 契約
    /// - 拒む: そのパスを測っていない表の DLL か、`base` のモジュールが無ければ `None`
    /// - 後: 実行ファイルと放さない DLL の数は [`STAYS`]、読み込んだ DLL は読み込んだ数、他の DLL と一緒に読み込まれた DLL は、import に書いた DLL が連れてきたなら [`STAYS`]、実行中に読み込んだ DLL が連れてきたなら 1 (guest/toolmod.golden) @test(sake::guests toolmod::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (探すだけ)
    pub(in crate::win) fn module_entry(&self, base: u32) -> Option<(&[u8], u32)> {
        if base == self.core.image_base {
            return Some((self.module_path(base)?, STAYS));
        }
        if let Some(module) = self.core.modules.iter().find(|module| module.base == base) {
            return Some((module.path.as_bytes(), if module.pinned { STAYS } else { module.loads }));
        }
        let (stem, module) = self.own.kernel32.table_modules.iter().find(|(_, module)| module.base == Some(base))?;
        if paths::RESIDENT.iter().any(|(name, _)| name == stem) {
            return Some((paths::measured(stem)?.as_bytes(), STAYS));
        }
        // 読み込んだ DLL は読み込み方で決まるパス、一緒に読み込まれただけの DLL はそのファイルの測ったパス。
        let path = match self.table_path(base) {
            TablePath::Known(path) => path,
            TablePath::Unmeasured | TablePath::NotTable if !module.imported && module.loads == 0 => paths::measured(stem)?,
            TablePath::Unmeasured | TablePath::NotTable => return None,
        };
        let brought_by_import = self.own.kernel32.table_modules.iter().any(|(name, other)| other.imported && closure(name).is_some_and(|loads| loads.contains(&stem.as_str())));
        let usage = match (module.imported, module.loads) {
            (true, _) => STAYS,
            (false, 0) => if brought_by_import { STAYS } else { 1 },
            (false, loads) => loads,
        };
        Some((path.as_bytes(), usage))
    }
}

pub mod forwarding;
pub mod together;
pub mod leave;
pub(in crate::win) mod lock;
pub mod plug;
pub(in crate::win) use self::plug::{Loader, resumed, returned, settled};
pub mod paths;
pub use self::paths::TablePath;
use self::paths::{KEPT, RESIDENT, brings_user32, keep_user32};
#[cfg(test)]
pub(in crate::win) use self::paths::NAMED_DLLS;
pub use self::paths::{CLASS_DLLS, named_dll, resident};
pub mod routes;
pub(in crate::win) use self::routes::apiset_host;

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
