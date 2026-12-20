//! 後からの読み込み (kernel32 の `LoadLibraryA`・`LoadLibraryExA`・`FreeLibrary`・`GetProcAddress`・
//! `DisableThreadLibraryCalls`)。
//!
//! 互換層が関数の表で作る DLL (ddraw など) はゲストのメモリに像が無いので、一つずつ 0 で埋めた
//! 一ページを置いて、その先頭をモジュールのハンドルにする。import に書かれたか、`LoadLibraryA` で
//! 読み込まれて `FreeLibrary` で全て放されていない表の DLL は読み込んだものとし、`GetModuleHandleA`
//! もそのハンドルを返す。全て放された表の DLL は読み込んでいない (NULL と ERROR_MOD_NOT_FOUND)。
//! 表の DLL の `GetProcAddress` は、import と同じく表の関数か、呼ばれたら止まる入口を返す (Windows で
//! 無い名前でも NULL にならない)。ゲストの DLL (実行ファイルと同じ所の DLL と sake の C のランタイム)
//! は読み込んだものだけを扱い、export の表を引く (guest/dynamic.golden)。
//! `LoadLibraryExA` の LOAD_LIBRARY_AS_DATAFILE は、無いファイル (Delphi・C++Builder の実行時が探す
//! 言語の資源の DLL「<実行ファイル>.JPN」) を ERROR_FILE_NOT_FOUND で断る (guest/loadex.golden)。

use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use std::collections::BTreeMap;

use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::kernel32::folders::read_name as read_file_name;
use crate::win::kernel32::path::{PathError, resolve};
use crate::host::{Create, OpenHow, StorageError};
use crate::win::error::WinError;
use crate::win::kernel32::library::{compared, module_stem, served};
use crate::win::{Env, GateTarget, Reply, Windows, state};
use crate::end::End;
use crate::guest::Va;
use crate::pe::Symbol;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;

/// 後からの読み込みの関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "DisableThreadLibraryCalls", disable_thread_library_calls),
    api!(Kernel32, "LoadLibraryA", load_library_a),
    api!(Kernel32, "LoadLibraryExA", load_library_ex_a),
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
    /// import に書かれた (プロセスの終わりまで読み込んだまま)。
    imported: bool,
    /// `LoadLibraryA` の数から `FreeLibrary` の数を引いた数。
    loads: u32,
}

/// 表の DLL: ".dll" を外した小文字の名前から状態へ。
pub(in crate::win) type TableModules = BTreeMap<String, TableModule>;

impl Windows {
    /// import に書かれた表の DLL を覚える。
    ///
    /// # 契約
    /// - 後: 互換層が作る DLL `module` は (表に関数が一つも無くても) 読み込んだものになる。Windows は import した DLL を
    ///   全て読み込むので、GetModuleHandleA がハンドルを返す (guest/delphiapp.golden の module.comctl32・module.ole32) @test(sake::guests dynamic::the_default_host_matches_windows) @test(sake::guests delphiapp::the_default_host_matches_windows)
    /// - 変える: self
    pub(in crate::win) fn imported_table(&mut self, module: &str) {
        let stem = module_stem(&compared(module)).to_owned();
        self.kernel32.table_modules.entry(stem).or_default().imported = true;
    }

    /// 読み込んだ表の DLL のハンドル (初めてならページを置く)。読み込んでいなければ `None`。
    ///
    /// # 契約
    /// - 前: `stem` は互換層が作る DLL の名前 @caller
    /// - 拒む: ページを置けなければ `Resource` の失敗
    /// - 後: import に書かれたか読み込まれたままなら、その DLL のハンドル @test(sake::guests dynamic::the_default_host_matches_windows)
    /// - 変える: self, env
    /// - 失敗: 変えうる env — ページを置く途中で止まる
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
    pub(in crate::win) fn table_named(&self, base: u32) -> Option<String> {
        self.kernel32.table_modules.iter().find(|(_, module)| module.base == Some(base)).map(|(stem, _)| stem.clone())
    }
}

/// ゲストの 0 で終わる名前を読む。
///
/// # 契約
/// - 拒む: 260 バイトを超える名前と ASCII でない名前は `Unsupported`
/// - 後: 名前の文字列、読めなければアクセス違反の返事 @test(sake::guests dynamic::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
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
/// - 拒む: NULL とパスを含む名前、読み込んでいないゲストの DLL (実行ファイルと同じ所の DLL) は `Unsupported`
/// - 後: 読み込んだゲストの DLL と実行ファイルはその基底、表の DLL は読み込んだ数を一つ増やしてハンドル (読み込んでいなかったなら最後のエラーを 0 にする)、どちらでもなければ NULL と ERROR_MOD_NOT_FOUND。他の成功は最後のエラーを変えない @test(sake::guests dynamic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ページを置くか最後のエラーを書く途中で止まる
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

/// データファイルとして読み込む (無いファイルだけを扱う)。
///
/// # 契約
/// - 拒む: パスの無い名前、在るファイル、ディレクトリ、[`resolve`] の扱わない名前は `Unsupported`、記憶域の失敗は `End`
/// - 後: 無いファイル (無いディレクトリの中も) は NULL と ERROR_FILE_NOT_FOUND @test(sake::guests loadex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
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

/// 名前の DLL を読み込み、そのハンドルを返す (`LoadLibraryA` と旗 0 の `LoadLibraryExA`)。
///
/// # 契約
/// - 拒む: NULL とパスを含む名前、読み込んでいないゲストの DLL (実行ファイルと同じ所の DLL) は `Unsupported`
/// - 後: 読み込んだゲストの DLL と実行ファイルはその基底、表の DLL は読み込んだ数を一つ増やしてハンドル (読み込んでいなかったなら最後のエラーを 0 にする)、どちらでもなければ NULL と ERROR_MOD_NOT_FOUND。他の成功は最後のエラーを変えない @test(sake::guests dynamic::the_default_host_matches_windows) @test(sake::guests loadex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ページを置くか最後のエラーを書く途中で止まる
fn load(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32) -> Result<Reply, End> {
    if name == 0 {
        return Err(unsupported(api, Kernel32Case::NullName));
    }
    let text = match read_name(ctx, api, name)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    if text.contains(['\\', '/']) {
        return Err(unsupported(api, Kernel32Case::NameWithPath));
    }
    let wanted = compared(&text);
    if let Some(loaded) = ctx.core().modules.iter().find(|loaded| loaded.name == wanted) {
        return Ok(Reply::Return(loaded.base));
    }
    if needs::exe_file_name(ctx).eq_ignore_ascii_case(&wanted) {
        return Ok(Reply::Return(ctx.core().image_base));
    }
    if needs::beside_exe(ctx, &wanted) {
        return Err(unsupported(api, Kernel32Case::LoadBesideExeLater));
    }
    let stem = module_stem(&wanted).to_owned();
    if !served(&stem) {
        return ctx.fail(WinError::MOD_NOT_FOUND, 0);
    }
    let module = ctx.dll_mut().table_modules.entry(stem.clone()).or_default();
    let fresh = !module.imported && module.loads == 0;
    module.loads = module.loads.checked_add(1).ok_or(unsupported(api, Kernel32Case::LoadCountOverflow))?;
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
fn free_library(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    if handle == ctx.core().image_base || ctx.core().modules.iter().any(|loaded| loaded.base == handle) {
        return Ok(Reply::Return(TRUE));
    }
    let Some(stem) = needs::table_named(ctx, handle) else {
        return ctx.fail(WinError::MOD_NOT_FOUND, FALSE);
    };
    let module = ctx.dll_mut().table_modules.get_mut(&stem).ok_or(state("表の DLL の状態が無い"))?;
    if module.loads == 0 && !module.imported {
        return ctx.fail(WinError::MOD_NOT_FOUND, FALSE);
    }
    module.loads = module.loads.saturating_sub(1);
    Ok(Reply::Return(TRUE))
}

/// 関数のアドレスを返す。
///
/// # 契約
/// - 拒む: 表の DLL の序数は `Unsupported`
/// - 後: 実行ファイル (NULL のハンドルを含む) とゲストの DLL は export の表の関数 (無ければ NULL と、名前なら ERROR_PROC_NOT_FOUND、序数なら ERROR_INVALID_ORDINAL)、読み込んだ表の DLL は表の関数か呼ばれたら止まる入口、どちらでもないハンドルは NULL と ERROR_MOD_NOT_FOUND @test(sake::guests dynamic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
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
    if let Some(loaded) = ctx.core().modules.iter().find(|loaded| loaded.base == handle) {
        let module = loaded.name.clone();
        return match needs::find_export(ctx, &module, &symbol)? {
            Some(addr) => Ok(Reply::Return(addr)),
            None => ctx.fail(not_found(&symbol), 0),
        };
    }
    let Some(stem) = needs::table_named(ctx, handle).filter(|stem| ctx.dll().table_modules.get(stem).is_some_and(|module| module.imported || module.loads != 0)) else {
        return ctx.fail(WinError::MOD_NOT_FOUND, 0);
    };
    let target = match (crate::win::api::Dll::named(&stem).and_then(|dll| crate::win::api::find_symbol(dll, &symbol)), symbol) {
        (Some(spec), _) => GateTarget::Api(spec),
        (None, Symbol::Name(text)) => GateTarget::Missing { module: format!("{stem}.dll"), symbol: text },
        (None, Symbol::Ordinal(_)) => return Err(unsupported(API, Kernel32Case::OrdinalNotInBuiltinTable)),
    };
    let addr = needs::gate_address(ctx, target).ok_or(End::Unsupported(crate::end::Unsupported::TooManyImports))?;
    Ok(Reply::Return(addr))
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
    if module != 0 && module == ctx.core().image_base {
        if ctx.core().tls.is_some() {
            return Err(unsupported("DisableThreadLibraryCalls", Kernel32Case::ExeWithTlsCallbacks));
        }
        return Ok(Reply::Return(TRUE));
    }
    if let Some(loaded) = ctx.parts().1.modules.iter_mut().find(|loaded| loaded.base == module) {
        loaded.thread_calls = false;
        return Ok(Reply::Return(TRUE));
    }
    let loaded_table = needs::table_named(ctx, module).is_some_and(|stem| ctx.dll().table_modules.get(&stem).is_some_and(|table| table.imported || table.loads != 0));
    if module != 0 && loaded_table {
        return Ok(Reply::Return(TRUE));
    }
    ctx.fail(WinError::MOD_NOT_FOUND, FALSE)
}
