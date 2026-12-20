//! 後からの読み込み (kernel32 の `LoadLibraryA`・`LoadLibraryExA`・`FreeLibrary`・`GetProcAddress`・
//! `DisableThreadLibraryCalls`)。
//!
//! 互換層が関数の表で作る DLL (ddraw など) はゲストのメモリに像が無いので、一つずつ 0 で埋めた
//! 一ページを置いて、その先頭をモジュールのハンドルにする。import に書かれたか、`LoadLibraryA` で
//! 読み込まれて `FreeLibrary` で全て放されていない表の DLL は読み込んだものとし、`GetModuleHandleA`
//! もそのハンドルを返す。全て放された表の DLL は読み込んでいない (NULL と ERROR_MOD_NOT_FOUND)。
//! 表の DLL の `GetProcAddress` は、Windows の DLL が export する名前 (guest/exports.golden) なら表の関数か
//! 呼ばれたら止まる入口を返し、export しない名前は NULL と ERROR_PROC_NOT_FOUND。ゲストの DLL (実行ファイルと同じ所の DLL と sake の C のランタイム)
//! は読み込んだものだけを扱い、export の表を引く (guest/dynamic.golden)。
//! `LoadLibraryExA` の LOAD_LIBRARY_AS_DATAFILE は、無いファイル (Delphi・C++Builder の実行時が探す
//! 言語の資源の DLL「<実行ファイル>.JPN」) を ERROR_FILE_NOT_FOUND で断る (guest/loadex.golden)。
//! `LoadLibraryExW` は、Windows で測った名前 (API の集まりの名前 api-ms-win-*・ext-ms-win-* と、その行き先の DLL) を
//! 測った行き先の DLL (kernelbase・kernel.appcore・combase を含む) として読み込み、最後のエラーも測ったとおりにする
//! (guest/loadexw.golden)。

use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use std::collections::BTreeMap;

use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::kernel32::folders::read_name as read_file_name;
use crate::win::kernel32::path::{PathError, resolve};
use crate::host::{Create, OpenHow, StorageError};
use crate::win::error::WinError;
use crate::win::kernel32::library::{compared, module_stem, read_wide_name, served};
use crate::win::{Env, GateTarget, Reply, Windows, state};
use crate::end::End;
use crate::guest::Va;
use crate::pe::Symbol;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;

/// 後からの読み込みの関数。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "DisableThreadLibraryCalls", disable_thread_library_calls),
    api!(Kernel32, "LoadLibraryA", load_library_a),
    api!(Kernel32, "LoadLibraryExA", load_library_ex_a),
    api!(Kernel32, "LoadLibraryExW", load_library_ex_w),
    api!(Kernel32, "FreeLibrary", free_library),
    api!(Kernel32, "GetProcAddress", get_proc_address),
];

/// 名前の長さの上限 (MAX_PATH、0 を含まない)。
const MAX_NAME: usize = 260;
/// ERROR_PROC_NOT_FOUND。
const PROC_NOT_FOUND: WinError = WinError(127);
/// ERROR_INVALID_ORDINAL。
const INVALID_ORDINAL: WinError = WinError(182);

/// export の表に無い名前か序数を引いたときの最後のエラー: 名前は ERROR_PROC_NOT_FOUND、序数は
/// ERROR_INVALID_ORDINAL (guest/dynamic.golden の exe.missing と exe.ordinal.outside)。
///
/// # 契約
/// - 後: 名前なら PROC_NOT_FOUND、序数なら INVALID_ORDINAL @test(sake::guests dynamic::the_default_host_matches_windows)
const fn not_found(symbol: &Symbol) -> WinError {
    match symbol {
        Symbol::Name(_) => PROC_NOT_FOUND,
        Symbol::Ordinal(_) => INVALID_ORDINAL,
    }
}

/// 表の DLL 一つの状態。
#[derive(Debug, Default)]
pub(in crate::win) struct TableModule {
    /// 置いたページ (ハンドル)。まだ置いていなければ `None`。
    base: Option<u32>,
    /// import に書かれたか、一度読み込むと放さない DLL (プロセスの終わりまで読み込んだまま)。
    imported: bool,
    /// `LoadLibraryA` の数から `FreeLibrary` の数を引いた数。
    loads: u32,
    /// Windows が覚えている DLL のパス (GetModuleFileNameA が書くもの)。読み込むたびに、その読み込み方で決まる。
    /// import に書かれた DLL は測っていないので `None`。
    path: Option<String>,
    /// クラスだけの DLL ([`CLASS_DLLS`]) を初めて読み込んだときに使った測った組の番号。
    measured_set: Option<usize>,
}

/// 表の DLL: ".dll" を外した小文字の名前から状態へ。
pub(in crate::win) type TableModules = BTreeMap<String, TableModule>;


/// 初めの表の DLL: どのプロセスにも読み込まれている DLL を、プロセスの終わりまで読み込んだままのものとして持つ。
///
/// # 契約
/// - 後: [`RESIDENT`] の DLL を import に書かれたものとして持つ表 @test(sake::guests loadexw::the_default_host_matches_windows)
pub(in crate::win) fn resident_modules() -> TableModules {
    RESIDENT.iter().map(|&(stem, path)| (stem.to_owned(), TableModule { base: None, imported: true, loads: 0, path: Some(path.to_owned()), measured_set: None })).collect()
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
            let other = self.kernel32.table_modules.entry(companion.to_owned()).or_default();
            if !other.imported && other.loads == 0 {
                other.path = Some(companion_path.to_owned());
            }
            other.imported = true;
        }
        self.kernel32.table_modules.entry(stem).or_default().imported = true;
    }

    /// 表の DLL `stem` を import したか読み込んだままか (ページは置かない)。
    ///
    /// # 契約
    /// - 後: import に書かれたか読み込まれたままなら真 @test(sake::guests dialog::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&Self, &str) -> bool)]
    pub(in crate::win) fn table_loaded(&self, stem: &str) -> bool {
        self.kernel32.table_modules.get(stem).is_some_and(|module| module.imported || module.loads != 0)
    }

    /// 読み込んだ表の DLL のハンドル (初めてならページを置く)。読み込んでいなければ `None`。
    ///
    /// # 契約
    /// - 前: `stem` は互換層が作る DLL の名前 @caller
    /// - 拒む: ページを置けなければ `Resource` の失敗
    /// - 後: import に書かれたか読み込まれたままなら、その DLL のハンドル @test(sake::guests dynamic::the_default_host_matches_windows)
    /// - 変える: self, env
    /// - 失敗: 変えうる env — ページを置く途中で止まる
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (探すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, &str) -> Result<Option<u32>, End>)]
    pub(in crate::win) fn table_handle(&mut self, env: &mut Env<'_>, stem: &str) -> Result<Option<u32>, End> {
        let loaded = self.kernel32.table_modules.get(stem).is_some_and(|module| module.imported || module.loads != 0);
        if !loaded {
            return Ok(None);
        }
        if let Some(base) = self.kernel32.table_modules.get(stem).and_then(|module| module.base) {
            return Ok(Some(base));
        }
        let page = self.system_page(env)?.map_err(End::Limit)?;
        let module = self.kernel32.table_modules.get_mut(stem).ok_or(state("表の DLL の状態が無い"))?;
        module.base = Some(page.get());
        Ok(Some(page.get()))
    }

    /// ハンドル `base` の表の DLL の名前。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: `base` にページを置いた表の DLL の名前、無ければ `None` @test(sake::guests dynamic::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, u32) -> Option<String>)]
    pub(in crate::win) fn table_named(&self, base: u32) -> Option<String> {
        self.kernel32.table_modules.iter().find(|(_, module)| module.base == Some(base)).map(|(stem, _)| stem.clone())
    }

    /// ハンドル `base` の読み込んだ表の DLL の、Windows が覚えているパス。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: `base` にページを置いた読み込んだ表の DLL があればそのパス (import に書かれた DLL は測っていない)、無ければ表の DLL でない @test(sake::guests loadexw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, u32) -> TablePath)]
    pub(in crate::win) fn table_path(&self, base: u32) -> TablePath<'_> {
        match self.kernel32.table_modules.values().find(|module| module.base == Some(base) && (module.imported || module.loads != 0)) {
            Some(TableModule { path: Some(path), .. }) => TablePath::Known(path),
            Some(TableModule { path: None, .. }) => TablePath::Unmeasured,
            None => TablePath::NotTable,
        }
    }
}


/// 表の DLL `stem` が読み込んでいないものか (import に無く数が 0、状態が無いものも) と、読み込んだ数。
///
/// # 契約
/// - 後: 読み込んでいないか、読み込んだ数 (状態が無ければ真と 0)
///
/// 篩型で絞らない: 数は読み込みの数で、u32 のどの値もとりうる (写すだけ)
#[flux_rs::spec(fn(&TableModules, &str) -> (bool, u32))]
fn load_state(modules: &TableModules, stem: &str) -> (bool, u32) {
    match modules.get(stem) {
        Some(module) => (!module.imported && module.loads == 0, module.loads),
        None => (true, 0),
    }
}

/// 表の DLL `stem` を読み込んだ数を一つ増やす。読み込んでいなかったなら、Windows が覚えるパスを `path` にし、[`KEPT`] の DLL
/// なら放さないものにして一緒に読み込む DLL も読み込み、[`CLASS_DLLS`] の DLL なら合う測った組でその後に読み込まれていた DLL の数も
/// 一つずつ増やす (そのパスは測っていない)。
///
/// # 契約
/// - 拒む: 数があふれるか、読み込んでいなかったのにパスが `None` (測っていない読み込み方) か、読み込む前の測っていない DLL の集まりに
///   合う測った組の無いクラスだけの DLL なら `End` で何も変えない
/// - 後: 読み込んだ数を一つ増やし、読み込んでいなかったかを返す @test(sake::guests loadexw::the_default_host_matches_windows) @test(sake::guests richedit::the_default_host_matches_windows) @test(sake::guests richctl::the_default_host_matches_windows)
/// - 変える: kernel32
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Kernel32, &str, &str, Option<String>) -> Result<bool, End>)]
fn count_load(kernel32: &mut Kernel32, api: &'static str, stem: &str, path: Option<String>) -> Result<bool, End> {
    let (fresh, loads) = load_state(&kernel32.table_modules, stem);
    let loads = loads.checked_add(1).ok_or(unsupported(api, Kernel32Case::LoadCountOverflow))?;
    if fresh && path.is_none() {
        return Err(unsupported(api, Kernel32Case::ApisetHostPathUnmeasured));
    }
    // クラスだけの DLL を初めて読み込むなら、読み込む前の測っていない DLL の集まりと同じ import の組を使い、その組で
    // 読み込まれていた DLL の数を一つずつ増やす。
    let mut companions = Vec::new();
    let mut measured_set = None;
    if fresh && let Some(class) = CLASS_DLLS.iter().find(|class| class.name == stem) {
        let index = paths::matching_set(class, &kernel32.unmeasured_loads()).ok_or(unsupported(api, Kernel32Case::ClassDllUnmeasuredImports))?;
        let set = class.sets.get(index).ok_or(state("測った組が無い"))?;
        for &companion in class.loads.iter().chain(set.extra) {
            let (_, companion_loads) = load_state(&kernel32.table_modules, companion);
            companions.push((companion, companion_loads.checked_add(1).ok_or(unsupported(api, Kernel32Case::LoadCountOverflow))?));
        }
        measured_set = Some(index);
    }
    for (companion, companion_loads) in companions {
        kernel32.table_modules.entry(companion.to_owned()).or_default().loads = companion_loads;
    }
    let module = kernel32.table_modules.entry(stem.to_owned()).or_default();
    module.loads = loads;
    if !fresh {
        return Ok(false);
    }
    module.path = path;
    module.measured_set = measured_set;
    if let Some(&(_, companion, companion_path)) = KEPT.iter().find(|(kept, _, _)| *kept == stem) {
        module.imported = true;
        let other = kernel32.table_modules.entry(companion.to_owned()).or_default();
        if !other.imported && other.loads == 0 {
            other.path = Some(companion_path.to_owned());
        }
        other.imported = true;
    }
    Ok(true)
}

/// ゲストの 0 で終わる名前を読む。
///
/// # 契約
/// - 拒む: 260 バイトを超える名前と ASCII でない名前は `Unsupported`
/// - 後: 名前の文字列、読めなければアクセス違反の返事 @test(sake::guests dynamic::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Result<String, Reply>, End>)]
fn read_name(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, addr: u32) -> Result<Result<String, Reply>, End> {
    let at = ctx.at();
    let bytes = match abi::read_name(ctx.process(), ctx.env(), Va::new(addr), MAX_NAME, unsupported(api, Kernel32Case::NameOver260Bytes)).or_raise(at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    match String::from_utf8(bytes) {
        Ok(text) if text.is_ascii() => Ok(Ok(text)),
        Ok(_) | Err(_) => Err(unsupported(api, Kernel32Case::NonAsciiName)),
    }
}

/// DLL を読み込み、そのハンドルを返す。
///
/// # 契約
/// - 拒む: NULL とパスを含む名前 (`C:\Windows\system32\` の下の表に無い DLL を除く)、読み込んでいないゲストの DLL (実行ファイルと同じ所の DLL) は `Unsupported`
/// - 後: `C:\Windows\system32\` の下の表に無い DLL は NULL と ERROR_MOD_NOT_FOUND。読み込んだゲストの DLL と実行ファイルはその基底、表の DLL (読み込んだクラスだけの DLL が一緒に読み込んだ DLL も) は読み込んだ数を一つ増やしてハンドル (読み込んでいなかったなら最後のエラーを 0 にする)、どちらでもなければ NULL と ERROR_MOD_NOT_FOUND。他の成功は最後のエラーを変えない @test(sake::guests dynamic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ページを置くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn load_library_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (u32,)) -> Result<Reply, End> {
    load(ctx, "LoadLibraryA", name)
}

/// LOAD_LIBRARY_AS_DATAFILE
const LOAD_LIBRARY_AS_DATAFILE: u32 = 0x2;

/// DLL を旗つきで読み込む。
///
/// # 契約
/// - 拒む: 0 でない予約の引数、0・LOAD_LIBRARY_AS_DATAFILE 以外の旗、旗 0 で [`load`] の拒む名前、データファイルのパスの無い名前・在るファイル・ディレクトリ・[`read_path`] の拒む名前は `Unsupported`
/// - 後: 旗 0 は `LoadLibraryA` と同じ。データファイルの無いファイル (無いディレクトリの中も) は NULL と ERROR_FILE_NOT_FOUND @test(sake::guests loadex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ページを置くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn load_library_ex_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name, file, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "LoadLibraryExA";
    if file != 0 {
        return Err(unsupported(API, Kernel32Case::NonzeroReservedArg));
    }
    match flags {
        0 => load(ctx, API, name),
        LOAD_LIBRARY_AS_DATAFILE => data_file(ctx, name),
        _ => Err(unsupported(API, Kernel32Case::OtherLoadFlags)),
    }
}

/// LOAD_LIBRARY_SEARCH_SYSTEM32
const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;
/// ERROR_SXS_KEY_NOT_FOUND
const SXS_KEY_NOT_FOUND: WinError = WinError(0x36B7);

/// 読み込んだ後の最後のエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum After {
    /// 変えない。
    Keep,
    /// この値にする。
    Set(WinError),
}

/// `LoadLibraryExW` で測った名前一つ: 名前 (小文字、".dll" を外す)、読み込む DLL (".dll" を外す)、
/// LOAD_LIBRARY_SEARCH_SYSTEM32 と旗 0 の後の最後のエラー (guest/loadexw.golden)。
#[derive(Clone, Copy, Debug)]
struct Route {
    /// 名前。
    name: &'static str,
    /// 読み込む DLL。
    target: &'static str,
    /// LOAD_LIBRARY_SEARCH_SYSTEM32 の後。
    system32: After,
    /// 旗 0 の後。
    plain: After,
}

/// 同じ DLL の名前として読み込み、最後のエラーを変えない名前。
///
/// # 契約
/// - 後: 二つの旗のどちらでも最後のエラーを変えない、`name` から `target` への道 @test(sake::guests loadexw::the_default_host_matches_windows)
const fn kept(name: &'static str, target: &'static str) -> Route {
    Route { name, target, system32: After::Keep, plain: After::Keep }
}

/// `LoadLibraryExW` で測った名前 (guest/loadexw.golden)。
const ROUTES: [Route; 23] = [
    kept("advapi32", "advapi32"),
    kept("api-ms-win-appmodel-runtime-l1-1-1", "kernel.appcore"),
    kept("api-ms-win-appmodel-runtime-l1-1-2", "kernel.appcore"),
    kept("api-ms-win-core-datetime-l1-1-1", "kernelbase"),
    kept("api-ms-win-core-fibers-l1-1-1", "kernelbase"),
    kept("api-ms-win-core-file-l1-2-2", "kernelbase"),
    kept("api-ms-win-core-file-l2-1-1", "kernelbase"),
    kept("api-ms-win-core-localization-l1-2-1", "kernelbase"),
    kept("api-ms-win-core-localization-obsolete-l1-2-0", "kernelbase"),
    kept("api-ms-win-core-processthreads-l1-1-2", "kernel32"),
    kept("api-ms-win-core-string-l1-1-0", "kernelbase"),
    kept("api-ms-win-core-synch-l1-2-0", "kernelbase"),
    kept("api-ms-win-core-sysinfo-l1-2-1", "kernelbase"),
    Route { name: "api-ms-win-core-winrt-l1-1-0", target: "combase", system32: After::Set(WinError::FILE_NOT_FOUND), plain: After::Set(WinError::FILE_NOT_FOUND) },
    kept("api-ms-win-core-xstate-l2-1-0", "kernelbase"),
    kept("api-ms-win-rtcore-ntuser-window-l1-1-0", "user32"),
    kept("api-ms-win-security-systemfunctions-l1-1-0", "advapi32"),
    kept("ext-ms-win-kernel32-package-current-l1-1-0", "kernel.appcore"),
    kept("ext-ms-win-ntuser-dialogbox-l1-1-0", "user32"),
    kept("ext-ms-win-ntuser-windowstation-l1-1-0", "user32"),
    kept("kernel32", "kernel32"),
    kept("kernelbase", "kernelbase"),
    Route { name: "user32", target: "user32", system32: After::Set(SXS_KEY_NOT_FOUND), plain: After::Keep },
];

impl Route {
    /// 旗の後の最後のエラー。
    ///
    /// # 契約
    /// - 後: LOAD_LIBRARY_SEARCH_SYSTEM32 なら `system32`、旗 0 なら `plain` @kani(load_ex_routes)
    const fn after(&self, system32: bool) -> After {
        if system32 { self.system32 } else { self.plain }
    }
}

/// `LoadLibraryExW` の旗が LOAD_LIBRARY_SEARCH_SYSTEM32 か。
///
/// # 契約
/// - 拒む: 0 と LOAD_LIBRARY_SEARCH_SYSTEM32 の他 (測っていない旗) は None
/// - 後: LOAD_LIBRARY_SEARCH_SYSTEM32 なら真、0 なら偽 @kani(load_ex_routes)
///
/// 篩型で絞らない: 旗はゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(u32) -> Option<bool>)]
const fn search_system32(flags: u32) -> Option<bool> {
    match flags {
        0 => Some(false),
        LOAD_LIBRARY_SEARCH_SYSTEM32 => Some(true),
        _ => None,
    }
}

/// 測った名前 `stem` の道。
///
/// # 契約
/// - 拒む: 測っていない名前は None
/// - 後: 同じ名前の道 (名前は表で一つずつ) @test(the_measured_routes_are_unique_and_keep_errors)
fn route_of(stem: &str) -> Option<&'static Route> {
    ROUTES.iter().find(|route| route.name == stem)
}

/// DLL を UTF-16 の名前と旗で読み込む。
///
/// # 契約
/// - 拒む: 0 でない予約の引数、0・LOAD_LIBRARY_SEARCH_SYSTEM32 以外の旗、NULL とパスを含む名前、測っていない API の集まりの名前と
///   KnownDLLs の名前、読み込んでいないゲストの DLL は `Unsupported`
/// - 後: 測った名前は、行き先が読み込んだゲストの DLL ならその基底、他はその行き先の DLL を読み込んだ数を一つ増やしてハンドルを返し、最後のエラーを測ったとおりにする。読み込んだゲストの
///   DLL と実行ファイルはその基底。どれでもなければ NULL と ERROR_MOD_NOT_FOUND @test(sake::guests loadexw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ページを置くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 予約の引数と旗はゲストの値で、u32 の全ての値をとる (測っていない値は Unsupported)
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, (Va, u32, u32)) -> Result<Reply, End>)]
fn load_library_ex_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name, file, flags): (Va, u32, u32)) -> Result<Reply, End> {
    const API: &str = "LoadLibraryExW";
    if file != 0 {
        return Err(unsupported(API, Kernel32Case::NonzeroReservedArg));
    }
    let Some(system32) = search_system32(flags) else { return Err(unsupported(API, Kernel32Case::OtherLoadFlags)) };
    if name.get() == 0 {
        return Err(unsupported(API, Kernel32Case::NullName));
    }
    let text = match read_wide_name(ctx, API, name)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    if text.contains(['\\', '/']) {
        return Err(unsupported(API, Kernel32Case::NameWithPath));
    }
    let wanted = compared(&text);
    let stem = module_stem(&wanted).to_owned();
    if let Some(route) = route_of(&stem) {
        // 行き先が sake のゲストの DLL (kernelbase.dll) なら、その DLL (GetModuleHandleA と同じハンドル)。
        let guest = [route.target, ".dll"].concat();
        if let Some(base) = ctx.core().modules.iter().find(|loaded| loaded.name == guest).map(|loaded| loaded.base) {
            if let After::Set(error) = route.after(system32) {
                ctx.set_last_error(error)?;
            }
            return Ok(Reply::Return(base));
        }
        let path = if route.name == route.target { Some(named_path(&text)) } else { APISET_PATHS.iter().find(|(host, _)| *host == route.target).map(|(_, path)| (*path).to_owned()) };
        count_load(ctx.dll_mut(), API, route.target, path)?;
        let handle = needs::table_handle(ctx, route.target)?.ok_or(state("読み込んだ表の DLL のハンドルが無い"))?;
        if let After::Set(error) = route.after(system32) {
            ctx.set_last_error(error)?;
        }
        return Ok(Reply::Return(handle));
    }
    if stem.starts_with("api-ms-") || stem.starts_with("ext-ms-") {
        return Err(unsupported(API, Kernel32Case::ApisetUnmeasured));
    }
    if let Some(base) = guest_module(ctx, API, &wanted)? {
        return Ok(Reply::Return(base));
    }
    if served(&stem) || Windows::known_dll(&wanted) {
        return Err(unsupported(API, Kernel32Case::LoadExUnmeasuredModule));
    }
    absent::unserved_or_missing(ctx, API, &wanted)
}

/// データファイルとして読み込む (無いファイルだけを扱う)。
///
/// # 契約
/// - 拒む: パスの無い名前、在るファイル、ディレクトリ、[`resolve`] の扱わない名前は `Unsupported`、記憶域の失敗は `End`
/// - 後: 無いファイル (無いディレクトリの中も) は NULL と ERROR_FILE_NOT_FOUND @test(sake::guests loadex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<Reply, End>)]
fn data_file(ctx: &mut Ctx<'_, '_, Kernel32>, name: u32) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "LoadLibraryExA";
    let text = match read_file_name(ctx.process(), ctx.env(), at, API, name)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    if !text.iter().any(|&byte| byte == b'\\' || byte == b'/') {
        // 区切りの無い名前は DLL を探す所を順に探すので、無いことを一つのパスでは決められない。
        return Err(unsupported(API, Kernel32Case::DatafileWithoutPath));
    }
    let path = match resolve(&text, ctx.core().code_page, &ctx.dll().current_dir) {
        Ok(path) => path,
        Err(PathError::Guest(error)) => return ctx.fail(error, 0),
        Err(PathError::Unsupported(case)) => return Err(unsupported(API, case)),
    };
    match ctx.env().host.open(&path, OpenHow { read: true, write: false, create: Create::Never, truncate: false }) {
        Ok(opened) => {
            ctx.env().host.close(opened.file);
            Err(unsupported(API, Kernel32Case::ExistingFileAsDatafile))
        }
        Err(StorageError::NotFound | StorageError::PathNotFound) => ctx.fail(WinError::FILE_NOT_FOUND, 0),
        Err(StorageError::IsDirectory) => Err(unsupported(API, Kernel32Case::DirectoryAsDatafile)),
        Err(error @ (StorageError::AccessDenied | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => Err(End::Host(error)),
    }
}

/// 読み込んだゲストの DLL か実行ファイルの名前なら、その基底。
///
/// # 契約
/// - 拒む: 読み込んでいないゲストの DLL (実行ファイルと同じ所の DLL) は `api` の `Unsupported`
/// - 後: 読み込んだゲストの DLL と実行ファイルはその基底、どちらでもなければ `None` @test(sake::guests dynamic::the_default_host_matches_windows) @test(sake::guests loadexw::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 基底はゲストの番地で、u32 の全ての値をとる
#[flux_rs::sig(fn(&Ctx<Kernel32>, &str, &str) -> Result<Option<u32>, End>)]
fn guest_module(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, wanted: &str) -> Result<Option<u32>, End> {
    if let Some(loaded) = ctx.core().modules.iter().find(|loaded| loaded.name == wanted) {
        return Ok(Some(loaded.base));
    }
    if needs::exe_file_name(ctx).eq_ignore_ascii_case(wanted) {
        return Ok(Some(ctx.core().image_base));
    }
    if needs::beside_exe(ctx, wanted) {
        return Err(unsupported(api, Kernel32Case::LoadBesideExeLater));
    }
    Ok(None)
}

/// 名前の DLL を読み込み、そのハンドルを返す (`LoadLibraryA` と旗 0 の `LoadLibraryExA`)。
///
/// # 契約
/// - 拒む: NULL とパスを含む名前、読み込んでいないゲストの DLL (実行ファイルと同じ所の DLL) は `Unsupported`
/// - 後: 読み込んだゲストの DLL と実行ファイルはその基底、表の DLL (読み込んだクラスだけの DLL が一緒に読み込んだ DLL も) は読み込んだ数を一つ増やしてハンドル (読み込んでいなかったなら最後のエラーを 0 にする)、どちらでもなければ NULL と ERROR_MOD_NOT_FOUND。他の成功は最後のエラーを変えない @test(sake::guests dynamic::the_default_host_matches_windows) @test(sake::guests loadex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ページを置くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Reply, End>)]
fn load(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32) -> Result<Reply, End> {
    if name == 0 {
        return Err(unsupported(api, Kernel32Case::NullName));
    }
    let text = match read_name(ctx, api, name)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    if text.contains(['\\', '/']) {
        return load_full_name(ctx, api, &text);
    }
    let wanted = compared(&text);
    if let Some(base) = guest_module(ctx, api, &wanted)? {
        return Ok(Reply::Return(base));
    }
    let stem = module_stem(&wanted).to_owned();
    if !served(&stem) && !loaded_companion(&ctx.dll().table_modules, &stem) {
        return absent::unserved_or_missing(ctx, api, &wanted);
    }
    let fresh = count_load(ctx.dll_mut(), api, &stem, Some(named_path(&text)))?;
    let handle = needs::table_handle(ctx, &stem)?.ok_or(state("読み込んだ表の DLL のハンドルが無い"))?;
    if fresh {
        // Windows は読み込んでいない DLL を読み込むと最後のエラーを 0 にする。
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(handle))
}

/// 読み込んだ数を一つ減らす。
///
/// # 契約
/// - 拒む: 表の DLL の状態が無ければ `state` の失敗
/// - 後: 表の DLL は読み込んだ数を一つ減らして TRUE (0 になり import にも無ければ読み込んでいないものになる)。ゲストの DLL と実行ファイルは何もせずに TRUE。どれでもなければ FALSE と ERROR_MOD_NOT_FOUND @test(sake::guests dynamic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn free_library(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    if handle == ctx.core().image_base || ctx.core().modules.iter().any(|loaded| loaded.base == handle) {
        return Ok(Reply::Return(TRUE));
    }
    let Some(stem) = needs::table_named(ctx, handle) else {
        return ctx.fail(WinError::MOD_NOT_FOUND, FALSE);
    };
    if class_dll_release_unmeasured(&ctx.dll().table_modules, &stem) {
        return Err(unsupported("FreeLibrary", Kernel32Case::ClassDllRelease));
    }
    let module = ctx.dll_mut().table_modules.get_mut(&stem).ok_or(state("表の DLL の状態が無い"))?;
    if module.loads == 0 && !module.imported {
        return ctx.fail(WinError::MOD_NOT_FOUND, FALSE);
    }
    module.loads = module.loads.saturating_sub(1);
    Ok(Reply::Return(TRUE))
}

/// 表の DLL `stem` が、読み込んだクラスだけの DLL ([`CLASS_DLLS`]) が数えた DLL か (riched32 の後の riched20 は読み込んで
/// あるので、名前で読み込むと読み込んだ数を増やして同じハンドルを返す)。
///
/// # 契約
/// - 後: 読み込んだクラスだけの DLL が数えうる DLL ([`ClassDll::loads`] と組の `extra`) で、読み込んであれば真 @test(class_dll_release_is_refused_only_where_unmeasured)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&TableModules, &str) -> bool)]
fn loaded_companion(modules: &TableModules, stem: &str) -> bool {
    let loaded = |name: &str| modules.get(name).is_some_and(|module| module.imported || module.loads != 0);
    CLASS_DLLS.iter().any(|class| (class.loads.contains(&stem) || class.sets.iter().any(|set| set.extra.contains(&stem))) && loaded(class.name) && loaded(stem))
}

/// 表の DLL `stem` を一つ放すと、測っていない [`CLASS_DLLS`] の手放し (クラスだけの DLL を全て放すか、それが一緒に
/// 読み込んだ DLL を放す) になるか。
///
/// # 契約
/// - 後: import に無いクラスだけの DLL の最後の読み込みか、読み込んだクラスだけの DLL が数えうる DLL ([`ClassDll::loads`] と組の `extra`) で import に無いものなら真 @test(class_dll_release_is_refused_only_where_unmeasured)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&TableModules, &str) -> bool)]
fn class_dll_release_unmeasured(modules: &TableModules, stem: &str) -> bool {
    CLASS_DLLS.iter().any(|&ClassDll { name: dll, loads: companions, sets, .. }| {
        let loaded = modules.get(dll).is_some_and(|module| module.imported || module.loads != 0);
        let last = modules.get(dll).is_some_and(|module| !module.imported && module.loads == 1);
        let counted = companions.contains(&stem) || sets.iter().any(|set| set.extra.contains(&stem));
        // 実行ファイルが import する DLL は放しても読み込んだまま (GetModuleHandleA で見え続ける) なので測った通り。
        let imported = modules.get(stem).is_some_and(|module| module.imported);
        (dll == stem && last) || (counted && loaded && !imported)
    })
}

/// 関数のアドレスを返す。
///
/// # 契約
/// - 拒む: 表の DLL の序数は `Unsupported`
/// - 後: 実行ファイル (NULL のハンドルを含む) とゲストの DLL は export の表の関数 (無ければ NULL と、名前なら ERROR_PROC_NOT_FOUND、序数なら ERROR_INVALID_ORDINAL)、読み込んだ表の DLL は表の関数か呼ばれたら止まる入口、どちらでもないハンドルは NULL と ERROR_MOD_NOT_FOUND @test(sake::guests dynamic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn get_proc_address(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, name): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetProcAddress";
    // 上位の 16 ビットが 0 なら序数。
    let symbol = if name >> 16 == 0 {
        Symbol::Ordinal(u16::try_from(name).map_err(|_| state("序数"))?)
    } else {
        match read_name(ctx, API, name)? {
            Ok(text) => Symbol::Name(text),
            Err(reply) => return Ok(reply),
        }
    };
    // NULL のハンドルも実行ファイルとして引く (guest/dynamic.golden の exe.null)。
    if handle == 0 || handle == ctx.core().image_base {
        return match needs::find_image_export(ctx, &symbol)? {
            Some(addr) => Ok(Reply::Return(addr)),
            None => ctx.fail(not_found(&symbol), 0),
        };
    }
    let loaded_table = |ctx: &Ctx<'_, '_, Kernel32>, stem: &str| ctx.dll().table_modules.get(stem).is_some_and(|module| module.imported || module.loads != 0);
    let stem = if let Some(loaded) = ctx.core().modules.iter().find(|loaded| loaded.base == handle) {
        let module = loaded.name.clone();
        if let Some(addr) = needs::find_export(ctx, &module, &symbol)? {
            return Ok(Reply::Return(addr));
        }
        // sake のゲストの DLL が Windows の表の DLL (kernelbase.dll) なら、ゲストに無い関数は表の DLL として引く
        // (guest/loadexw.golden の kernelbase の FlsAlloc など)。
        let stem = module_stem(&module).to_owned();
        if !loaded_table(ctx, &stem) {
            return ctx.fail(not_found(&symbol), 0);
        }
        stem
    } else {
        match needs::table_named(ctx, handle).filter(|stem| loaded_table(ctx, stem)) {
            Some(stem) => stem,
            None => return ctx.fail(WinError::MOD_NOT_FOUND, 0),
        }
    };
    if let Some(addr) = needs::guest_entry(ctx, &stem, &symbol)? {
        return Ok(Reply::Return(addr));
    }
    let text = match symbol {
        Symbol::Name(text) => text,
        ordinal @ Symbol::Ordinal(_) => match crate::win::api::Dll::named(&stem).and_then(|dll| crate::win::api::find_symbol(dll, &ordinal)) {
            Some(spec) => {
                let addr = needs::gate_address(ctx, GateTarget::Api(spec)).ok_or(End::Unsupported(crate::end::Unsupported::TooManyImports))?;
                return Ok(Reply::Return(addr));
            }
            None => return Err(unsupported(API, Kernel32Case::OrdinalNotInBuiltinTable)),
        },
    };
    let target = match table_symbol(&stem, &text) {
        Lookup::Api(spec) => GateTarget::Api(spec),
        Lookup::Missing => GateTarget::Missing { module: format!("{stem}.dll"), symbol: text },
        Lookup::Absent => return ctx.fail(PROC_NOT_FOUND, 0),
        Lookup::Unmeasured => return Err(unsupported(API, Kernel32Case::ExportsUnmeasured)),
    };
    let addr = needs::gate_address(ctx, target).ok_or(End::Unsupported(crate::end::Unsupported::TooManyImports))?;
    Ok(Reply::Return(addr))
}

/// 表の DLL の名前を引いた結果。
#[derive(Debug)]
enum Lookup<S> {
    /// 互換層の関数。
    Api(S),
    /// Windows の DLL が export するが、互換層が持たない関数 (呼ばれたら止まる入口)。
    Missing,
    /// Windows の DLL が export しない名前 (NULL と ERROR_PROC_NOT_FOUND)。
    Absent,
    /// export の名前を Windows で測っていない DLL。
    Unmeasured,
}

/// 表の DLL `stem` の名前 `name` を引く。Windows の export の表 (guest/exports.golden) に在る名前だけが在る。
/// kernelbase の関数は kernel32 の表の同じ名前の関数 (kernel32 の export は kernelbase へ回す)。互換層だけの DLL (sake) は
/// その表がそのまま export。
///
/// # 契約
/// - 後: Windows が export し互換層の表に在れば `Api`、互換層に無ければ `Missing`、Windows が export しなければ `Absent`、
///   export を測っていない DLL は `Unmeasured` @test(sake::guests loadexw::the_default_host_matches_windows) @test(sake::guests dynamic::the_default_host_matches_windows)
fn table_symbol(stem: &str, name: &str) -> Lookup<&'static Api> {
    let symbol = Symbol::Name(name.to_owned());
    let own = crate::win::api::Dll::named(stem);
    let served = if stem == "kernelbase" { Some(crate::win::api::Dll::Kernel32) } else { own };
    let spec = served.and_then(|dll| crate::win::api::find_symbol(dll, &symbol));
    // sake の DLL は Windows に無く、互換層の表がそのまま export。
    let exported = match own {
        Some(crate::win::api::Dll::Sake) => Some(spec.is_some()),
        _ => crate::win::exports::exported(stem, name),
    };
    lookup(exported, spec)
}

/// Windows が export するか (`exported`、測っていなければ None) と互換層の関数 (`spec`) からの結果。
///
/// # 契約
/// - 後: export し関数があれば `Api`、関数が無ければ `Missing`、export しなければ `Absent`、測っていなければ `Unmeasured` @kani(proc_lookup_decision)
const fn lookup<S: Copy>(exported: Option<bool>, spec: Option<S>) -> Lookup<S> {
    match (exported, spec) {
        (Some(true), Some(spec)) => Lookup::Api(spec),
        (Some(true), None) => Lookup::Missing,
        (Some(false), _) => Lookup::Absent,
        (None, _) => Lookup::Unmeasured,
    }
}

/// DLL のスレッドの初めと終わりの知らせを止める。
///
/// # 契約
/// - 拒む: TLS の関数を持つ実行ファイル (その知らせが止まるかを Windows で測っていない) は `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: 読み込んだゲストの DLL は以後 DLL_THREAD_ATTACH・DLL_THREAD_DETACH を知らせずに TRUE。実行ファイルと読み込んだ表の DLL は TRUE。どれでもないハンドル (NULL を含む) は MOD_NOT_FOUND で FALSE。成功は最後のエラーを変えない @test(sake::guests sysmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn disable_thread_library_calls(ctx: &mut Ctx<'_, '_, Kernel32>, (module,): (Va,)) -> Result<Reply, End> {
    let module = module.get();
    let exe = module != 0 && module == ctx.core().image_base;
    let guest = ctx.core().modules.iter().position(|loaded| loaded.base == module);
    let loaded_table = needs::table_named(ctx, module).is_some_and(|stem| ctx.dll().table_modules.get(&stem).is_some_and(|table| table.imported || table.loads != 0));
    match thread_calls_answer(HandleKind { null: module == 0, exe, exe_tls: ctx.core().tls.is_some(), guest: guest.is_some(), loaded_table }) {
        ThreadCalls::Unmeasured => Err(unsupported("DisableThreadLibraryCalls", Kernel32Case::ExeWithTlsCallbacks)),
        ThreadCalls::Done => Ok(Reply::Return(TRUE)),
        ThreadCalls::StopGuest => {
            if let Some(loaded) = guest.and_then(|index| ctx.parts().1.modules.get_mut(index)) {
                loaded.thread_calls = false;
            }
            Ok(Reply::Return(TRUE))
        }
        ThreadCalls::NotFound => ctx.fail(WinError::MOD_NOT_FOUND, FALSE),
    }
}

/// DisableThreadLibraryCalls に渡したハンドルが何か。
#[derive(Clone, Copy, Debug)]
struct HandleKind {
    /// NULL。
    null: bool,
    /// 実行ファイルの基底。
    exe: bool,
    /// 実行ファイルが TLS の関数を持つ。
    exe_tls: bool,
    /// 読み込んだゲストの DLL の基底。
    guest: bool,
    /// 読み込んだ表の DLL のハンドル。
    loaded_table: bool,
}

/// DisableThreadLibraryCalls の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ThreadCalls {
    /// Windows で測っていない (TLS の関数を持つ実行ファイル)。
    Unmeasured,
    /// 何も変えず TRUE。
    Done,
    /// ゲストの DLL の知らせを止めて TRUE。
    StopGuest,
    /// MOD_NOT_FOUND で FALSE。
    NotFound,
}

/// ハンドルの種類からの答え (guest/sysmisc.golden の threadcalls.*)。
///
/// # 契約
/// - 後: 実行ファイルは TLS の関数があれば測っていない・無ければ TRUE、ゲストの DLL は知らせを止めて TRUE、NULL でない読み込んだ表の DLL は TRUE、他は MOD_NOT_FOUND @kani(thread_calls_decision)
const fn thread_calls_answer(module: HandleKind) -> ThreadCalls {
    if module.exe {
        return if module.exe_tls { ThreadCalls::Unmeasured } else { ThreadCalls::Done };
    }
    if module.guest {
        return ThreadCalls::StopGuest;
    }
    if !module.null && module.loaded_table { ThreadCalls::Done } else { ThreadCalls::NotFound }
}

mod paths;
pub(in crate::win) use paths::{PathSource, TablePath, path_source};
use paths::{APISET_PATHS, KEPT, RESIDENT, named_path};
pub(in crate::win) use paths::{CLASS_DLLS, ClassDll};
use fullname::load_full_name;
mod absent;
mod fullname;

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::{After, ROUTES, SXS_KEY_NOT_FOUND, route_of};
    use crate::win::error::WinError;

    /// 測った名前は昇順で一つずつ、引けば同じ道。最後のエラーを変えるのは winrt (どちらの旗も
    /// ERROR_FILE_NOT_FOUND) と user32 (LOAD_LIBRARY_SEARCH_SYSTEM32 だけ ERROR_SXS_KEY_NOT_FOUND) だけ (guest/loadexw.golden)。
    /// 名前で読み込むと、Windows は渡した綴りのまま System32 の下のパスを覚え、拡張子が無ければ ".DLL" を足す
    /// (guest/loadexw.golden の user32 → user32.DLL)。
    /// 体験版の `C:\Windows\system32\usp10.dll` は名前だけを取り出し、他の形 (別のディレクトリ、深い道、空の名前、
    /// 別のドライブ) は取り出さない。
    #[test]
    fn system32_names_split_like_the_trial() {
        assert_eq!(super::paths::system32_file(r"C:\Windows\system32\usp10.dll"), Some("usp10.dll"));
        assert_eq!(super::paths::system32_file("c:/WINDOWS/System32/usp10.dll"), Some("usp10.dll"));
        assert_eq!(super::paths::system32_file(r"C:\Windows\usp10.dll"), None);
        assert_eq!(super::paths::system32_file(r"C:\Windows\system32\sub\usp10.dll"), None);
        assert_eq!(super::paths::system32_file(r"C:\Windows\system32\"), None);
        assert_eq!(super::paths::system32_file(r"D:\Windows\system32\usp10.dll"), None);
        assert_eq!(super::paths::system32_file("usp10.dll"), None);
    }

    /// riched32 の最後の読み込みと、riched32 が読み込まれている間の riched20 を放すのは測っていない。riched32 を二つ
    /// 読み込んだ一つ目、読み込んでいない DLL、実行ファイルが import する DLL、他の DLL は放せる。
    #[test]
    fn class_dll_release_is_refused_only_where_unmeasured() {
        let module = |loads| super::TableModule { base: None, imported: false, loads, path: None, measured_set: None };
        let mut modules = super::TableModules::new();
        modules.insert("riched32".to_owned(), module(1));
        modules.insert("riched20".to_owned(), module(1));
        modules.insert("winmm".to_owned(), module(1));
        assert!(super::class_dll_release_unmeasured(&modules, "riched32"));
        assert!(super::class_dll_release_unmeasured(&modules, "riched20"));
        assert!(!super::class_dll_release_unmeasured(&modules, "winmm"));
        assert!(super::loaded_companion(&modules, "riched20"));
        assert!(!super::loaded_companion(&modules, "riched32"));
        // 実行ファイルが import する comctl32 は riched32 の後でも放せる (体験版 2061 の FreeLibrary)。
        modules.insert("comctl32".to_owned(), super::TableModule { imported: true, ..module(2) });
        assert!(!super::class_dll_release_unmeasured(&modules, "comctl32"));
        modules.insert("comctl32".to_owned(), module(1));
        assert!(super::class_dll_release_unmeasured(&modules, "comctl32"));
        modules.insert("riched32".to_owned(), module(2));
        assert!(!super::class_dll_release_unmeasured(&modules, "riched32"));
        assert!(super::class_dll_release_unmeasured(&modules, "riched20"));
        modules.insert("riched32".to_owned(), module(0));
        assert!(!super::class_dll_release_unmeasured(&modules, "riched32"));
        assert!(!super::class_dll_release_unmeasured(&modules, "riched20"));
        assert!(!super::loaded_companion(&modules, "riched20"));
    }

    #[test]
    fn the_loaded_paths_keep_the_measured_spelling() {
        assert_eq!(super::named_path("user32"), r"C:\Windows\System32\user32.DLL");
        assert_eq!(super::named_path("advapi32"), r"C:\Windows\System32\advapi32.DLL");
        assert_eq!(super::named_path("kernel32.dll"), r"C:\Windows\System32\kernel32.dll");
        assert!(super::RESIDENT.iter().all(|(_, path)| path.starts_with(r"C:\Windows\")));
    }

    #[test]
    fn the_measured_routes_are_unique_and_keep_errors() {
        for pair in ROUTES.windows(2) {
            assert!(pair.first().map(|route| route.name) < pair.get(1).map(|route| route.name), "{pair:?}");
        }
        for route in &ROUTES {
            assert!(route_of(route.name).is_some_and(|found| found.name == route.name && found.target == route.target), "{}", route.name);
            let (system32, plain) = match route.name {
                "api-ms-win-core-winrt-l1-1-0" => (After::Set(WinError::FILE_NOT_FOUND), After::Set(WinError::FILE_NOT_FOUND)),
                "user32" => (After::Set(SXS_KEY_NOT_FOUND), After::Keep),
                _ => (After::Keep, After::Keep),
            };
            assert_eq!((route.after(true), route.after(false)), (system32, plain), "{}", route.name);
        }
        assert!(route_of("api-ms-win-core-unmeasured-l1-1-0").is_none());
    }
}
