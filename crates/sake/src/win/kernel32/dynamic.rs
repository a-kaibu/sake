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
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use crate::win::args::{Flags, Hinstance};
use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use crate::win::handles::Handle;
use sake_ordered::BTreeMap;

use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::kernel32::folders::{Chars, read_name as read_file_name};
use crate::win::kernel32::names::name_page;
use crate::win::kernel32::path::{PathError, resolve};
use crate::host::{Create, OpenHow, StorageError};
use crate::win::error::WinError;
use crate::win::kernel32::library::{compared, module_file, module_stem, read_wide_name, served};
use crate::win::{Env, GateTarget, Reply, Windows, state};
use crate::end::End;
use crate::guest::Va;
use crate::pe::Symbol;
use crate::win::leaf::Requests;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;
use crate::win::word::Word;

/// 後からの読み込みの関数。
pub static APIS: [Api; 8] = [
    api!(Kernel32, "SetDefaultDllDirectories", set_default_dll_directories),
    api!(Kernel32, "DisableThreadLibraryCalls", disable_thread_library_calls),
    api!(Kernel32, "LoadLibraryA", load_library_a),
    api!(Kernel32, "LoadLibraryW", load_library_w),
    api!(Kernel32, "LoadLibraryExA", load_library_ex_a),
    api!(Kernel32, "LoadLibraryExW", load_library_ex_w),
    api!(Kernel32, "FreeLibrary", free_library),
    api!(Kernel32, "GetProcAddress", get_proc_address),
];

/// LOAD_LIBRARY_SEARCH_APPLICATION_DIR
const SEARCH_APPLICATION_DIR: u32 = 0x200;
/// LOAD_LIBRARY_SEARCH_USER_DIRS
const SEARCH_USER_DIRS: u32 = 0x400;
/// LOAD_LIBRARY_SEARCH_DEFAULT_DIRS (実行ファイルと同じ所・System32・足した所)
const SEARCH_DEFAULT_DIRS: u32 = 0x1000;
/// LOAD_LIBRARY_SAFE_CURRENT_DIRS (Windows 実機は受け付ける。guest/x64shell.golden)。
const SEARCH_SAFE_CURRENT_DIRS: u32 = 0x2000;

/// 旗 `flags` の SetDefaultDllDirectories の後に、実行ファイルと同じ所を探さないか。受け付けない旗は `None`。
///
/// # 契約
/// - 後: 0 と、APPLICATION_DIR・USER_DIRS・SYSTEM32・DEFAULT_DIRS・SAFE_CURRENT_DIRS の外の旗は `None`。APPLICATION_DIR も DEFAULT_DIRS も無ければ真 @test(sake::guests x64shell::the_default_host_matches_windows) @test(the_default_directories_accept_only_search_flags)
///
/// 篩型で絞らない: 旗はゲストの値で、u32 の全ての値をとる
const fn leaves_out_the_exe_dir(flags: u32) -> Option<bool> {
    let known = SEARCH_APPLICATION_DIR | SEARCH_USER_DIRS | routes::LOAD_LIBRARY_SEARCH_SYSTEM32 | SEARCH_DEFAULT_DIRS | SEARCH_SAFE_CURRENT_DIRS;
    if flags == 0 || flags & !known != 0 {
        return None;
    }
    Some(flags & (SEARCH_APPLICATION_DIR | SEARCH_DEFAULT_DIRS) == 0)
}

/// 名前だけの読み込みで DLL を探す所を `flags` にする。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`leaves_out_the_exe_dir`] の受け付けない旗は 0 と ERROR_INVALID_PARAMETER で何も変えない。他は探す所を覚えて 1 @test(sake::guests x64shell::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn set_default_dll_directories(ctx: &mut Ctx<'_, '_, Kernel32>, (flags,): (Flags,)) -> Result<Reply, End> {
    let Some(left_out) = leaves_out_the_exe_dir(flags.0) else { return ctx.fail(WinError::INVALID_PARAMETER, 0) };
    ctx.dll_mut().exe_dir_unsearched = left_out;
    Ok(Reply::Return(1))
}

/// 名前の長さの上限 (MAX_PATH、0 を含まない)。
const MAX_NAME: usize = 260;
/// ERROR_PROC_NOT_FOUND。
const PROC_NOT_FOUND: WinError = WinError::code::<127>();
/// ERROR_INVALID_ORDINAL。
const INVALID_ORDINAL: WinError = WinError::code::<182>();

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
#[derive(Debug, Default, Save)]
pub(in crate::win) struct TableModule {
    /// 置いたページ (ハンドル)。まだ置いていなければ `None`。
    #[save(1)]
    base: Option<u32>,
    /// import に書かれたか、一度読み込むと放さない DLL (プロセスの終わりまで読み込んだまま)。
    #[save(2)]
    imported: bool,
    /// 名前を GetProcAddress で一度でも引き当てたか ([`forwarding::FORWARDING`] の DLL の最初だけ最後のエラーが変わる)。
    #[save(3)]
    resolved: bool,
    /// `LoadLibraryA` の数から `FreeLibrary` の数を引いた数。
    #[save(4)]
    loads: u32,
    /// Windows が覚えている DLL のパス (GetModuleFileNameA が書くもの)。読み込むたびに、その読み込み方で決まる。
    /// import に書かれた DLL は測っていないので `None`。
    #[save(5)]
    path: Option<String>,
    /// クラスだけの DLL ([`CLASS_DLLS`]) を初めて読み込んだときに使った測った組の位置。
    #[save(6)]
    measured_set: Option<paths::SetIndex>,
}

/// 測った組の位置の無い [`TableModule`] の欄 (base・imported・loads・path) を並べた形。大きさを比べるためだけに使う。
type TableModuleWithoutSet = (Option<u32>, bool, u32, Option<String>);

// 表の DLL の状態は起動のときから表に並ぶので、大きくすると全ての実行の確保が増える (bench の起動の alloc_bytes)。
// 測った組の位置は詰め物に収める (どのポインタの幅でも、位置の無い形と同じ大きさ)。
const _: () = assert!(core::mem::size_of::<TableModule>() == core::mem::size_of::<TableModuleWithoutSet>(), "TableModule の測った組の位置が詰め物に収まらない (起動の確保が増える)");

/// 表の DLL: ".dll" を外した小文字の名前から状態へ。
pub(in crate::win) type TableModules = BTreeMap<String, TableModule>;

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

/// 表の DLL `stem` が読み込んでいないものか (import に無く数が 0、状態が無いものも) と、読み込んだ数。
fn load_state(modules: &TableModules, stem: &str) -> (bool, u32) {
    match modules.get(stem) {
        Some(module) => (!module.imported && module.loads == 0, module.loads),
        None => (true, 0),
    }
}

/// 名前で読み込んだ DLL `stem` の、Windows が覚えるパス。comctl32 は実行ファイルの manifest が求める版で変わる。
///
/// # 契約
/// - 拒む: manifest を読めなければ `End`
/// - 後: [`named_path`] のパス。manifest の comctl32 の版を測っていない comctl32 は `None` @test(sake::guests loadcc6::the_default_host_matches_windows) @test(sake::guests loadexw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 名前はどの長さでも (比べてつなぐだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &str) -> Result<Option<String>, End>)]
fn loaded_path(ctx: &mut Ctx<'_, '_, Kernel32>, stem: &str, text: &str) -> Result<Option<String>, End> {
    if stem != "comctl32" {
        return Ok(Some(named_path(stem, text, false)));
    }
    let controls = super::manifest::common_controls(ctx)?;
    Ok(controls.measured.then(|| named_path(stem, text, controls.version6)))
}

/// 表の DLL `stem` を読み込んだ数を一つ増やす。読み込んでいなかったなら、Windows が覚えるパスを `path` にし、[`KEPT`] の DLL
/// なら放さないものにして一緒に読み込む DLL も読み込み、[`brings_user32`] の DLL なら user32 と gdi32 を放さないものにし、[`CLASS_DLLS`] の DLL ならどの組でも読み込まれる DLL と、合う測った組でその後に読み込まれていた DLL の数も
/// 一つずつ増やす (そのパスは測っていない)。
///
/// # 契約
/// - 拒む: 数があふれるか、読み込んでいなかったのにパスが `None` (測っていない読み込み方) なら `End` で何も変えない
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
    // クラスだけの DLL を初めて読み込むなら、どの組でも読み込まれる DLL と、読み込む前の測っていない DLL の集まりと同じ import の
    // 組で読み込まれていた DLL の数を一つずつ増やす。同じ組が無ければ、他に読み込まれる DLL を問われたときに断る
    // (Kernel32::class_dll_may_load)。
    let mut companions = Vec::new();
    let mut measured_set = None;
    if fresh && let Some(class) = CLASS_DLLS.iter().find(|class| class.name == stem) {
        measured_set = paths::matching_set(class, &kernel32.unmeasured_loads());
        let extra = measured_set.and_then(|index| index.of(class)).map(|set| set.extra).absent(Absent::NotFound, &[][..]);
        for &companion in class.loads.iter().copied().flatten().chain(extra) {
            let (_, companion_loads) = load_state(&kernel32.table_modules, companion);
            companions.push((companion, companion_loads.checked_add(1).ok_or(unsupported(api, Kernel32Case::LoadCountOverflow))?));
        }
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
    if brings_user32(stem) {
        keep_user32(&mut kernel32.table_modules);
    }
    together::keep_stays(&mut kernel32.table_modules, stem);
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
/// - 後: `C:\Windows\system32\` の下の表に無い DLL は NULL と ERROR_MOD_NOT_FOUND。読み込んだゲストの DLL と実行ファイルはその基底、表の DLL (読み込んだクラスだけの DLL が一緒に読み込んだ DLL も) は読み込んだ数を一つ増やしてハンドル (最後のエラーは [`needs::left_by_load`] のとおり)、どちらでもなければ NULL と ERROR_MOD_NOT_FOUND。他の成功は最後のエラーを変えない @test(sake::guests dynamic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ページを置くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn load_library_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (Va,)) -> Result<Reply, End> {
    load(ctx, "LoadLibraryA", name.get(), Chars::Ansi, false)
}

/// `LoadLibraryA` と同じく、名前を UTF-16 で受ける。
///
/// # 契約
/// - 拒む: [`load`] の拒む名前は `Unsupported`
/// - 後: [`load`] の答え @test(sake::guests loadplug::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`load`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn load_library_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (Va,)) -> Result<Reply, End> {
    load(ctx, "LoadLibraryW", name.get(), Chars::Wide, false)
}

/// LOAD_WITH_ALTERED_SEARCH_PATH
const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x8;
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Handle, Flags)) -> Result<Reply, End>)]
fn load_library_ex_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name, file, flags): (Va, Handle, Flags)) -> Result<Reply, End> {
    const API: &str = "LoadLibraryExA";
    if file.0 != 0 {
        return Err(unsupported(API, Kernel32Case::NonzeroReservedArg));
    }
    match flags.0 {
        0 => load(ctx, API, name.get(), Chars::Ansi, false),
        LOAD_WITH_ALTERED_SEARCH_PATH => load(ctx, API, name.get(), Chars::Ansi, true),
        LOAD_LIBRARY_AS_DATAFILE => data_file(ctx, name.get()),
        _ => Err(unsupported(API, Kernel32Case::OtherLoadFlags)),
    }
}

/// DLL を UTF-16 の名前と旗で読み込む。
///
/// # 契約
/// - 拒む: 0 でない予約の引数、0・LOAD_LIBRARY_SEARCH_SYSTEM32 以外の旗、NULL とパスを含む名前、測っていない API の集まりの名前と
///   KnownDLLs の名前、Windows で読み込んであったかを測っていない行き先 (combase・user32)、読み込んでいないゲストの DLL は `Unsupported`
/// - 後: 測った名前は、行き先が読み込んだゲストの DLL ならその基底、他はその行き先の DLL を読み込んだ数を一つ増やしてハンドルを返し、行き先が Windows で初めて読み込まれたなら最後のエラーを測った値にする (他は変えない)。読み込んだゲストの
///   DLL と実行ファイルはその基底。どれでもなければ NULL と ERROR_MOD_NOT_FOUND @test(sake::guests loadexw::the_default_host_matches_windows) @test(sake::guests apisetcom::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ページを置くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 予約の引数と旗はゲストの値で、u32 の全ての値をとる (測っていない値は Unsupported)
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, (Va, Handle, Flags)) -> Result<Reply, End>)]
fn load_library_ex_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name, file, flags): (Va, Handle, Flags)) -> Result<Reply, End> {
    const API: &str = "LoadLibraryExW";
    if file.0 != 0 {
        return Err(unsupported(API, Kernel32Case::NonzeroReservedArg));
    }
    if name.get() == 0 {
        return Err(unsupported(API, Kernel32Case::NullName));
    }
    let text = match read_wide_name(ctx, API, name)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    if text.contains(['\\', '/']) {
        return match flags.0 {
            0 => load(ctx, API, name.get(), Chars::Wide, false),
            LOAD_WITH_ALTERED_SEARCH_PATH => load(ctx, API, name.get(), Chars::Wide, true),
            _ => Err(unsupported(API, Kernel32Case::NameWithPath)),
        };
    }
    if !measured_flags(flags.0) {
        return Err(unsupported(API, Kernel32Case::OtherLoadFlags));
    }
    let wanted = compared(&text);
    let stem = module_stem(&wanted).to_owned();
    if let Some(route) = route_of(&stem) {
        // 行き先が sake のゲストの DLL (kernelbase.dll) なら、その DLL (GetModuleHandleA と同じハンドル)。
        let guest = [route.target, ".dll"].concat();
        if let Some(base) = ctx.core().modules.iter().find(|loaded| loaded.name == guest).map(|loaded| loaded.base) {
            return Ok(Reply::Return(base));
        }
        let error = match first_load(route.target) {
            First::Keep => None,
            First::Set(error) => ctx.dll().first_load_in_windows(route.target).ok_or(unsupported(API, Kernel32Case::ApisetHostMaybeLoaded))?.then_some(error),
        };
        let path = if route.name == route.target { loaded_path(ctx, &stem, &text)? } else { APISET_PATHS.iter().find(|(host, _)| *host == route.target).map(|(_, path)| (*path).to_owned()) };
        count_load(ctx.dll_mut(), API, route.target, path)?;
        let handle = needs::table_handle(ctx, route.target)?.ok_or(state("読み込んだ表の DLL のハンドルが無い"))?;
        if let Some(error) = error {
            ctx.set_last_error(error)?;
        }
        return Ok(Reply::Return(handle));
    }
    if stem.starts_with("api-ms-") || stem.starts_with("ext-ms-") {
        return Err(unsupported(API, Kernel32Case::ApisetUnmeasured));
    }
    if let Some(reply) = guest_module(ctx, API, &wanted)? {
        return Ok(reply);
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
    let path = match resolve(&text, name_page(ctx), &ctx.dll().current_dir) {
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
/// - 拒む: [`plug::again`]・[`plug::named`] の拒むもの
/// - 後: 読み込んだゲストの DLL は数を増やしてその基底、実行ファイルはその基底、実行ファイルと同じ所の読み込んでいない DLL は読み込みを始めた答え、どれでもなければ `None` @test(sake::guests dynamic::the_default_host_matches_windows) @test(sake::guests loadexw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み込みの途中で止まる
///
/// 篩型で絞らない: 基底はゲストの番地で、u32 の全ての値をとる
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, &str, &str) -> Result<Option<Reply>, End>)]
fn guest_module(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, wanted: &str) -> Result<Option<Reply>, End> {
    if ctx.core().modules.iter().any(|loaded| loaded.name == wanted) {
        return plug::again(ctx, api, wanted).map(Some);
    }
    if needs::exe_file_name(ctx).eq_ignore_ascii_case(wanted) {
        return Ok(Some(Reply::Return(ctx.core().image_base)));
    }
    if needs::beside_exe(ctx, wanted) {
        if ctx.dll().exe_dir_unsearched {
            return Err(unsupported(api, Kernel32Case::ExeDirUnsearched));
        }
        return plug::named(ctx, api, wanted).map(Some);
    }
    Ok(None)
}

/// 名前の DLL を読み込み、そのハンドルを返す (`LoadLibraryA` と旗 0 の `LoadLibraryExA`)。
///
/// # 契約
/// - 拒む: NULL とパスを含む名前、読み込んでいないゲストの DLL (実行ファイルと同じ所の DLL)、API の集まりの名前で読み込んでいない表の無い行き先は `Unsupported`
/// - 後: 読み込んだゲストの DLL と実行ファイルはその基底、API の集まりの名前で読み込んだ表の無い行き先は読み込んだ数を一つ増やして同じハンドル (最後のエラーは変えない) @test(sake::guests apisetcom::the_default_host_matches_windows)、表の DLL (読み込んだクラスだけの DLL が一緒に読み込んだ DLL も) は読み込んだ数を一つ増やしてハンドル (最後のエラーは [`needs::left_by_load`] のとおり)、どちらでもなければ NULL と ERROR_MOD_NOT_FOUND。他の成功は最後のエラーを変えない @test(sake::guests loaddmo::the_default_host_matches_windows) @test(sake::guests loaddx43::the_default_host_matches_windows) @test(sake::guests dynamic::the_default_host_matches_windows) @test(sake::guests loadex::the_default_host_matches_windows) @test(sake::guests loadusp::the_default_host_matches_windows) @test(sake::guests wtsnotif::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ページを置くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Chars, bool) -> Result<Reply, End>)]
fn load(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, chars: Chars, altered: bool) -> Result<Reply, End> {
    if name == 0 {
        return Err(unsupported(api, Kernel32Case::NullName));
    }
    let read = match chars {
        Chars::Ansi => read_name(ctx, api, name)?,
        Chars::Wide => read_wide_name(ctx, api, Va::new(name))?,
    };
    let text = match read {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    if text.contains(['\\', '/']) {
        if paths::system32_file(&text).is_none() {
            return plug::load_path(ctx, api, name, chars, altered);
        }
        return load_full_name(ctx, api, &text);
    }
    let wanted = compared(&text);
    if let Some(reply) = guest_module(ctx, api, &wanted)? {
        return Ok(reply);
    }
    let stem = module_stem(&wanted).to_owned();
    if let Some(&(_, path)) = APISET_PATHS.iter().find(|(host, _)| *host == stem)
        && !served(&stem)
    {
        // API の集まりの行き先のうち、表の無い DLL は、API の集まりの名前で読み込んだ後なら同じハンドル (guest/apisetcom.golden)。初めて名前で
        // 読み込むことは測っていない。
        if load_state(&ctx.dll().table_modules, &stem).0 {
            return Err(unsupported(api, Kernel32Case::UnloadedApisetHost));
        }
        count_load(ctx.dll_mut(), api, &stem, Some(path.to_owned()))?;
        return needs::table_handle(ctx, &stem)?.ok_or(state("読み込んだ表の DLL のハンドルが無い")).map(Reply::Return);
    }
    if !served(&stem) && !loaded_companion(&ctx.dll().table_modules, &stem) {
        return absent::unserved_or_missing(ctx, api, &wanted);
    }
    let left = needs::left_by_load(ctx, api, &stem)?;
    let path = loaded_path(ctx, &stem, &text)?;
    count_load(ctx.dll_mut(), api, &stem, path)?;
    let handle = needs::table_handle(ctx, &stem)?.ok_or(state("読み込んだ表の DLL のハンドルが無い"))?;
    if let Some(error) = left {
        ctx.set_last_error(error)?;
    }
    Ok(Reply::Return(handle))
}

/// 読み込んだ数を一つ減らす。
///
/// # 契約
/// - 拒む: [`release_table`] と [`plug::free`] の拒むもの
/// - 後: 表の DLL は読み込んだ数を一つ減らして TRUE (0 になり import にも無ければ読み込んでいないものになり、名前だけの DLL は最後のエラーを [`paths::NamedDll::released`] にする)。ゲストの DLL は [`plug::free`]、実行ファイルは何もせずに TRUE。どれでもなければ FALSE と ERROR_MOD_NOT_FOUND @test(sake::guests dynamic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Requests, (Hinstance,)) -> Result<Reply, End>)]
fn free_library(ctx: &mut Ctx<'_, '_, Kernel32>, mut requests: Requests<'_, '_>, (handle,): (Hinstance,)) -> Result<Reply, End> {
    if handle.0 == ctx.core().image_base {
        return Ok(Reply::Return(TRUE));
    }
    if ctx.core().modules.iter().any(|loaded| loaded.base == handle.0) {
        return plug::free(ctx, handle.0);
    }
    if release_table(ctx, &mut requests, "FreeLibrary", handle.0)? { Ok(Reply::Return(TRUE)) } else { ctx.fail(WinError::MOD_NOT_FOUND, FALSE) }
}

/// 表の DLL `stem` が、読み込んだクラスだけの DLL ([`CLASS_DLLS`]) が数えた DLL か (riched32 の後の riched20 は読み込んで
/// あるので、名前で読み込むと読み込んだ数を増やして同じハンドルを返す)。
///
/// # 契約
/// - 後: 読み込んだクラスだけの DLL が数えうる DLL ([`ClassDll::loads`] と組の `extra`) で、読み込んであれば真 @test(class_dll_release_is_refused_only_where_unmeasured)
///
/// 篩型で絞らない: 整数を受け取らず返さない
fn loaded_companion(modules: &TableModules, stem: &str) -> bool {
    let loaded = |name: &str| modules.get(name).is_some_and(|module| module.imported || module.loads != 0);
    CLASS_DLLS.iter().any(|class| (class.always_loads(stem) || class.sets.iter().any(|set| set.extra.contains(&stem))) && loaded(class.name) && loaded(stem))
}

/// 表の DLL `stem` を一つ放すと、測っていない [`CLASS_DLLS`] の手放し (クラスだけの DLL を全て放すか、それが一緒に
/// 読み込んだ DLL を放す) になるか。
///
/// # 契約
/// - 後: import に無いクラスだけの DLL の最後の読み込みか、読み込んだクラスだけの DLL が数えうる DLL ([`ClassDll::loads`] と組の `extra`) で import に無いものなら真 ([`Release::refused`]) @test(class_dll_release_is_refused_only_where_unmeasured)
///
/// 篩型で絞らない: 整数を受け取らず返さない
fn class_dll_release_unmeasured(modules: &TableModules, stem: &str) -> bool {
    CLASS_DLLS.iter().any(|class| {
        let dll = class.name;
        let loaded = modules.get(dll).is_some_and(|module| module.imported || module.loads != 0);
        let last = modules.get(dll).is_some_and(|module| !module.imported && module.loads == 1);
        let counted = class.always_loads(stem) || class.sets.iter().any(|set| set.extra.contains(&stem));
        let imported = modules.get(stem).is_some_and(|module| module.imported);
        Release { class_last: dll == stem && last, counted, class_loaded: loaded, imported }.refused()
    })
}

/// 関数のアドレスを返す。
///
/// # 契約
/// - 拒む: 序数を測っていない表の DLL の、互換層に無い序数と、コモンコントロール版 6 を求める実行ファイルの、版 5.82 が export しない comctl32 の名前と序数は `Unsupported`
/// - 後: 実行ファイル (NULL のハンドルを含む) とゲストの DLL は export の表の関数 (無ければ NULL と、名前なら ERROR_PROC_NOT_FOUND、序数なら ERROR_INVALID_ORDINAL)、読み込んだ表の DLL は表の関数か呼ばれたら止まる入口 (Windows の export に無い名前と序数は実行ファイルと同じく NULL)、どちらでもないハンドルは NULL と ERROR_MOD_NOT_FOUND @test(sake::guests dynamic::the_default_host_matches_windows)。回送の DLL ([`forwarding::FORWARDING`]) の最初に引き当てた名前は、回送先の DLL を読み込んでいなければ、それを読み込んだ後の最後のエラーにする @test(sake::guests loadusp::the_default_host_matches_windows) @test(sake::guests loadfwd::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hinstance, Va)) -> Result<Reply, End>)]
fn get_proc_address(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, name): (Hinstance, Va)) -> Result<Reply, End> {
    const API: &str = "GetProcAddress";
    // 上位の 16 ビットが 0 なら序数。
    let symbol = if name.get() >> 16 == 0 {
        Symbol::Ordinal(u16::try_from(name.get()).map_err(|_| state("序数"))?)
    } else {
        match read_name(ctx, API, name.get())? {
            Ok(text) => Symbol::Name(text),
            Err(reply) => return Ok(reply),
        }
    };
    // NULL のハンドルも実行ファイルとして引く (guest/dynamic.golden の exe.null)。
    if handle.0 == 0 || handle.0 == ctx.core().image_base {
        return match needs::find_image_export(ctx, &symbol)? {
            Some(addr) => Ok(Reply::Return(addr)),
            None => ctx.fail(not_found(&symbol), 0),
        };
    }
    let loaded_table = |ctx: &Ctx<'_, '_, Kernel32>, stem: &str| needs::table_present(ctx, stem);
    let wide = needs::word(ctx) == Word::Wide;
    let stem = if let Some(loaded) = ctx.core().modules.iter().find(|loaded| loaded.base == handle.0) {
        // x64 のプロセスでは、x64 の DLL (プログラムの DLL と msvcrt.dll) の export はそのまま引ける。32 ビットの版の DLL の番地は渡さない。
        let (module, callable) = (loaded.name.clone(), loaded.wide == wide);
        if callable && let Some(addr) = needs::find_export(ctx, &module, &symbol)? {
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
        match needs::table_named(ctx, handle.0).filter(|stem| loaded_table(ctx, stem) || needs::companion(ctx, stem)) {
            Some(stem) => stem,
            None => return ctx.fail(WinError::MOD_NOT_FOUND, 0),
        }
    };
    if wide {
        return wide_address(ctx, &stem, &symbol);
    }
    if let Some(addr) = needs::guest_entry(ctx, &stem, &symbol)? {
        return Ok(Reply::Return(addr));
    }
    let symbol = named_ordinal(&stem, symbol);
    let leaves = ctx.core().leaves;
    let (found, text, unmeasured) = match &symbol {
        Symbol::Name(text) => (table_symbol(leaves, &stem, text), text.clone(), unsupported(API, Kernel32Case::ExportsUnmeasured)),
        Symbol::Ordinal(ordinal) => (nameless_symbol(leaves, &stem, *ordinal), format!("#{ordinal}"), unsupported(API, Kernel32Case::OrdinalNotInBuiltinTable)),
    };
    let target = match found {
        Lookup::Api(spec) => GateTarget::Api(spec),
        Lookup::Missing => GateTarget::Missing { module: module_file(&stem), symbol: text },
        // コモンコントロール版 6 は 5.82 に無い関数 (TaskDialogIndirect など) も export する。その表は測っていない。
        Lookup::Absent if stem == "comctl32" && super::manifest::common_controls(ctx)?.version6 => return Err(unmeasured),
        Lookup::Absent => return ctx.fail(not_found(&symbol), 0),
        Lookup::Unmeasured => return Err(unmeasured),
    };
    forwarding::resolved(ctx, &stem)?;
    let addr = needs::gate_address(ctx, target).ok_or(End::Unsupported(crate::end::Unsupported::TooManyImports))?;
    Ok(Reply::Return(addr))
}

/// x64 のプログラムから見た、読み込んだ表の DLL `stem` の `symbol` のアドレス。
///
/// # 契約
/// - 拒む: x64 の版の export を測っていない DLL と序数は `Unsupported`
/// - 後: x64 の DLL が export する名前か序数なら x64 から呼べる入口 (x64 から呼べない関数は、呼ばれたら止まる入口)。しないものは NULL と ERROR_PROC_NOT_FOUND @test(sake::guests x64proc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn wide_address(ctx: &mut Ctx<'_, '_, Kernel32>, stem: &str, symbol: &Symbol) -> Result<Reply, End> {
    const API: &str = "GetProcAddress";
    let entry = match symbol {
        Symbol::Name(name) => match crate::win::exports::exported_wide(stem, name) {
            None => return Err(unsupported(API, Kernel32Case::ExportsUnmeasured)),
            Some(false) => return ctx.fail(not_found(symbol), 0),
            Some(true) => name.clone(),
        },
        // 名前の無い序数の有る無しは x64 でも同じ (guest/x64proc.golden の ordinal.*)。
        Symbol::Ordinal(ordinal) => match by_ordinal(stem, *ordinal) {
            Some(Exported::Named(name)) if crate::win::exports::exported_wide(stem, name) == Some(true) => name.to_owned(),
            Some(Exported::Nameless) => crate::win::api::nameless(stem, *ordinal).map_or_else(|| format!("#{ordinal}"), str::to_owned),
            Some(Exported::Absent) => return ctx.fail(not_found(symbol), 0),
            Some(Exported::Named(_)) | None => return Err(unsupported(API, Kernel32Case::OrdinalNotInBuiltinTable)),
        },
    };
    forwarding::resolved(ctx, stem)?;
    needs::wide_entry(ctx, stem, &entry).map(Reply::Return)
}

/// 表の DLL の名前を引いた結果。
#[derive(Debug)]
enum Lookup<S> {
    /// 互換層の関数。
    Api(S),
    /// Windows の DLL が export するが、互換層が持たない関数 (呼ばれたら止まる入口)。
    Missing,
    /// Windows の DLL が export しない名前か序数 (NULL と [`not_found`])。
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
fn table_symbol(leaves: Shelf, stem: &str, name: &str) -> Lookup<&'static Api> {
    let symbol = Symbol::Name(name.to_owned());
    let own = crate::win::api::Dll::named(stem);
    let served = if stem == "kernelbase" { Some(crate::win::api::Dll::Kernel32) } else { own };
    let spec = served.and_then(|dll| leaves.find_symbol(dll, &symbol));
    // 互換層だけの DLL は Windows に無く、互換層の表がそのまま export。
    let exported = match own {
        Some(dll) if dll.is_hosted() => Some(spec.is_some()),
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
    let loaded_table = needs::table_named(ctx, module).is_some_and(|stem| needs::table_present(ctx, &stem));
    match thread_calls_answer(HandleKind { null: module == 0, exe, exe_tls: ctx.view().exe_tls().is_some(), guest: guest.is_some(), loaded_table }) {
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

mod counts;
mod forwarding;
mod together;
pub(super) use self::counts::{count_found, release};
use self::counts::release_table;
mod leave;
pub(in crate::win) mod lock;
mod ordinal;
mod plug;
pub(in crate::win) use self::plug::{Loader, resumed, returned, settled};
mod paths;
pub(in crate::win) use self::paths::{PathSource, TablePath, path_source};
use self::paths::{APISET_PATHS, KEPT, RESIDENT, brings_user32, keep_user32, named_path};
#[cfg(test)]
pub(in crate::win) use self::paths::NAMED_DLLS;
pub(in crate::win) use self::paths::{CLASS_DLLS, named_dll, resident};
use self::paths::Release;
use self::fullname::load_full_name;
mod absent;
mod routes;
use self::routes::{First, first_load, measured_flags, route_of};
pub(in crate::win) use self::routes::apiset_host;
use self::ordinal::{named_ordinal, nameless_symbol};
use crate::win::exports::{Exported, by_ordinal};
use crate::win::leaf::Shelf;
mod fullname;

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
