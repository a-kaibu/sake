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

pub mod counts;
pub mod loads;
pub mod ordinal;

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;

use std::borrow::Cow;
use sake_kernel32_core::counts::Word as Halves;
use sake::win::args::{Flags, Hinstance};
use sake::win::cases::Kernel32Case;
use sake::win::{Reply, abi, state};
use sake::win::abi::Guest;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::error::WinError;
use sake::win::kernel32::library::{module_file, module_stem};
use sake::end::End;
use sake::guest::Va;
use sake::pe::Symbol;
use sake::win::leaf::Shelf;
use sake::win::ctx::Ctx;
use sake::win::kernel32::{Kernel32, needs};
use sake::win::word::Word;
use crate::dynamic::loads::{Errands, loads};
use sake_winload::loading::calls::{FreeLibrary, LoadLibraryA, LoadLibraryExA, LoadLibraryExW, LoadLibraryW, Loads};
use crate::dynamic::ordinal::{named_ordinal, nameless_symbol};
use sake::win::exports::{Exported, by_ordinal};

/// 後からの読み込みの関数。
pub static APIS: [Api; 8] = [
    api!(Kernel32, "SetDefaultDllDirectories", portable set_default_dll_directories),
    api!(Kernel32, "DisableThreadLibraryCalls", disable_thread_library_calls),
    api!(Kernel32, "LoadLibraryA", step(loads, via Errands) Loads<LoadLibraryA>),
    api!(Kernel32, "LoadLibraryW", step(loads, via Errands) Loads<LoadLibraryW>),
    api!(Kernel32, "LoadLibraryExA", step(loads, via Errands) Loads<LoadLibraryExA>),
    api!(Kernel32, "LoadLibraryExW", step(loads, via Errands) Loads<LoadLibraryExW>),
    api!(Kernel32, "FreeLibrary", step(loads, via Errands) Loads<FreeLibrary>),
    api!(Kernel32, "GetProcAddress", portable get_proc_address),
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
const fn leaves_out_the_exe_dir(flags: u32) -> Option<bool> {
    let known = SEARCH_APPLICATION_DIR | SEARCH_USER_DIRS | sake_kernel32_core::ledger::routes::LOAD_LIBRARY_SEARCH_SYSTEM32 | SEARCH_DEFAULT_DIRS | SEARCH_SAFE_CURRENT_DIRS;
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

/// ゲストの 0 で終わる名前を読む。
///
/// # 契約
/// - 拒む: 260 バイトを超える名前と ASCII でない名前は `Unsupported`
/// - 後: 名前の文字列、読めなければアクセス違反の返事 @test(sake::guests dynamic::the_default_host_matches_windows)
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

/// 読み込んだ表の DLL `stem` の名前を引き当てたことを覚え、最後のエラーが変わるなら書く。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`sake_kernel32_core::ledger::Ledger::resolve`] の値が最後のエラーになる @test(sake::guests loadusp::the_default_host_matches_windows) @test(sake::guests loadfwd::the_default_host_matches_windows)
fn resolved(ctx: &mut Ctx<'_, '_, Kernel32>, stem: &str) -> Result<(), End> {
    let deeds = ctx.core().deeds;
    match ctx.dll_mut().ledger.resolve(stem, deeds) {
        Some(error) => ctx.set_last_error(error),
        None => Ok(()),
    }
}

/// 関数のアドレスを返す。
///
/// # 契約
/// - 拒む: 序数を測っていない表の DLL の、互換層に無い序数と、コモンコントロール版 6 を求める実行ファイルの、版 5.82 が export しない comctl32 の名前と序数は `Unsupported`
/// - 後: 実行ファイル (NULL のハンドルを含む) とゲストの DLL は export の表の関数 (無ければ NULL と、名前なら ERROR_PROC_NOT_FOUND、序数なら ERROR_INVALID_ORDINAL)、読み込んだ表の DLL は表の関数か呼ばれたら止まる入口 (Windows の export に無い名前と序数は実行ファイルと同じく NULL)、どちらでもないハンドルは NULL と ERROR_MOD_NOT_FOUND @test(sake::guests dynamic::the_default_host_matches_windows)。回送の DLL ([`sake_kernel32_core::ledger::forwarding::FORWARDING`]) の最初に引き当てた名前は、回送先の DLL を読み込んでいなければ、それを読み込んだ後の最後のエラーにする @test(sake::guests loadusp::the_default_host_matches_windows) @test(sake::guests loadfwd::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hinstance, Va)) -> Result<Reply, End>)]
fn get_proc_address(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, name): (Hinstance, Va)) -> Result<Reply, End> {
    const API: &str = "GetProcAddress";
    // 上位の 16 ビットが 0 なら序数。
    let symbol = if Halves(name.get()).high() == 0 {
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
    let stem = if let Some(loaded) = needs::modules(ctx).based(handle) {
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
        Symbol::Name(text) => (table_symbol(leaves, &stem, &symbol, text), Cow::Borrowed(text.as_str()), unsupported(API, Kernel32Case::ExportsUnmeasured)),
        Symbol::Ordinal(ordinal) => (nameless_symbol(leaves, &stem, *ordinal), Cow::Owned(format!("#{ordinal}")), unsupported(API, Kernel32Case::OrdinalNotInBuiltinTable)),
    };
    let target = match found {
        Lookup::Api(spec) => needs::Entry::Api(spec),
        Lookup::Missing => needs::Entry::Missing { module: module_file(&stem), symbol: text.into_owned() },
        // コモンコントロール版 6 は 5.82 に無い関数 (TaskDialogIndirect など) も export する。その表は測っていない。
        Lookup::Absent if stem == "comctl32" && crate::manifest::common_controls(ctx)?.version6 => return Err(unmeasured),
        Lookup::Absent => return ctx.fail(not_found(&symbol), 0),
        Lookup::Unmeasured => return Err(unmeasured),
    };
    resolved(ctx, &stem)?;
    let addr = needs::gate_address(ctx, target).ok_or(End::Unsupported(sake::end::Unsupported::TooManyImports))?;
    Ok(Reply::Return(addr))
}

/// x64 のプログラムから見た、読み込んだ表の DLL `stem` の `symbol` のアドレス。
///
/// # 契約
/// - 拒む: x64 の版の export を測っていない DLL と序数は `Unsupported`
/// - 後: x64 の DLL が export する名前か序数なら x64 から呼べる入口 (x64 から呼べない関数は、呼ばれたら止まる入口)。しないものは NULL と ERROR_PROC_NOT_FOUND @test(sake::guests x64proc::the_default_host_matches_windows)
fn wide_address(ctx: &mut Ctx<'_, '_, Kernel32>, stem: &str, symbol: &Symbol) -> Result<Reply, End> {
    const API: &str = "GetProcAddress";
    let entry = match symbol {
        Symbol::Name(name) => match sake::win::exports::exported_wide(stem, name) {
            None => return Err(unsupported(API, Kernel32Case::ExportsUnmeasured)),
            Some(false) => return ctx.fail(not_found(symbol), 0),
            Some(true) => name.clone(),
        },
        // 名前の無い序数の有る無しは x64 でも同じ (guest/x64proc.golden の ordinal.*)。
        Symbol::Ordinal(ordinal) => match by_ordinal(stem, *ordinal) {
            Some(Exported::Named(name)) if sake::win::exports::exported_wide(stem, name) == Some(true) => name.to_owned(),
            Some(Exported::Absent) if !(stem == "comctl32" && crate::manifest::common_controls(ctx)?.version6) => return ctx.fail(not_found(symbol), 0),
            Some(Exported::Nameless | Exported::Absent) => sake::win::api::nameless_or_number(stem, *ordinal),
            Some(Exported::Named(_)) | None => return Err(unsupported(API, Kernel32Case::OrdinalNotInBuiltinTable)),
        },
    };
    resolved(ctx, stem)?;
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
fn table_symbol(leaves: Shelf, stem: &str, symbol: &Symbol, name: &str) -> Lookup<&'static Api> {
    let own = sake::win::api::Dll::named(stem);
    let served = if stem == "kernelbase" { Some(sake::win::api::Dll::Kernel32) } else { own };
    let spec = served.and_then(|dll| leaves.find_symbol(dll, symbol));
    // 互換層だけの DLL は Windows に無く、互換層の表がそのまま export。
    let exported = match own {
        Some(dll) if dll.is_hosted() => Some(spec.is_some()),
        _ => sake::win::exports::exported(stem, name),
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
fn disable_thread_library_calls(ctx: &mut Ctx<'_, '_, Kernel32>, (module,): (Va,)) -> Result<Reply, End> {
    let module = module.get();
    let exe = module != 0 && module == ctx.core().image_base;
    let guest = needs::modules(ctx).based(Hinstance(module)).is_some();
    let loaded_table = needs::table_named(ctx, module).is_some_and(|stem| needs::table_present(ctx, &stem));
    match thread_calls_answer(HandleKind { null: module == 0, exe, exe_tls: ctx.view().exe_tls().is_some(), guest, loaded_table }) {
        ThreadCalls::Unmeasured => Err(unsupported("DisableThreadLibraryCalls", Kernel32Case::ExeWithTlsCallbacks)),
        ThreadCalls::Done => Ok(Reply::Return(TRUE)),
        ThreadCalls::StopGuest => {
            needs::modules_mut(ctx).silence(Hinstance(module)).map_err(|halt| sake::win::step::ended("DisableThreadLibraryCalls", halt))?;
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
