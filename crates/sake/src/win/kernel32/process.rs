//! プロセスの名前とコマンド行と起動の情報 (kernel32 の `GetCommandLineA`・`GetModuleFileNameA`・
//! `GetStartupInfoA`・`GetStartupInfoW`) と、プロセスの番号・終わり・エラーの表示の方法 (`GetCurrentProcessId`・
//! `GetCurrentProcess`・`ExitProcess`・`SetErrorMode`)。
//!
//! 実行ファイルは記憶域の根に置いたことにする: パスは `C:\<名前>`、コマンド行は `"C:\<名前>"` に
//! 空白一つと引数を続けたもの ([`crate::run::Program::command_line`])。コマンド行はプロセスを作るときに
//! システムの範囲へ一度だけ置き、`GetCommandLineA` はいつも同じ指し先を返す (guest/process.golden)。
//!
//! 起動の情報は、親が標準のハンドルを渡して (STARTF_USESTDHANDLES) 作ったプロセスのもの: デスクトップは
//! "WinSta0\Default"、題は実行ファイルのパス、標準のハンドルは `GetStdHandle` と同じ、他は 0
//! (guest/modules.golden)。

use crate::win::cases::Kernel32Case;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::kernel32::codepage::{ansi, wide};
use crate::win::error::WinError;
use crate::win::{Env, PAGE, Reply, Windows, state};
use crate::end::End;
use crate::guest::align_up;
use kome::Resource;
use crate::win::api::CURRENT_PROCESS;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;
use crate::win::kernel32::dynamic::{PathSource, TablePath, path_source};

/// プロセスの名前とコマンド行の関数。
pub static APIS: [Api; 10] = [
    api!(Kernel32, "GetCommandLineA", get_command_line_a),
    api!(Kernel32, "GetCommandLineW", get_command_line_w),
    api!(Kernel32, "GetModuleFileNameA", get_module_file_name_a),
    api!(Kernel32, "GetModuleFileNameW", get_module_file_name_w),
    api!(Kernel32, "GetStartupInfoA", get_startup_info_a),
    api!(Kernel32, "GetStartupInfoW", get_startup_info_w),
    api!(Kernel32, "SetHandleCount", set_handle_count),
    api!(Kernel32, "GetCurrentProcess", get_current_process),
    api!(Kernel32, "ExitProcess", exit_process),
    api!(Kernel32, "SetErrorMode", set_error_mode),
];

/// `STARTUPINFOA` の大きさ。
const STARTUP_INFO_LEN: u32 = 68;
/// 親が標準のハンドルを渡した印。
const STARTF_USESTDHANDLES: u32 = 0x100;
/// 起動の情報のデスクトップの名前。
const DESKTOP: &[u8] = b"WinSta0\\Default";

/// プロセスの名前とコマンド行。
#[derive(Debug, Default)]
pub(in crate::win) struct Process {
    /// 実行ファイルのパス。
    exe_path: String,
    /// 実行ファイルのパスの、既定の ANSI コードページのバイト (GetModuleFileNameA が書くもの)。
    pub(in crate::win::kernel32) exe_ansi: Vec<u8>,
    /// ゲストのメモリに置いたコマンド行 (0 で終わる)。
    command_line: u32,
    /// 同じコマンド行の UTF-16 (0 の語で終わる。GetCommandLineW が返す、A 版とは別の場所)。
    command_line_wide: u32,
    /// ゲストのメモリに置いたデスクトップの名前と題 (どちらも 0 で終わる)。
    desktop: u32,
    title: u32,
    /// 同じ名前と題の UTF-16 (どちらも 0 の語で終わる。GetStartupInfoW が渡す、A 版とは別の場所)。
    desktop_wide: u32,
    title_wide: u32,
}

impl Process {
    /// 実行ファイルのファイルの名前 (パスの最後の部分)。
    ///
    /// # 契約
    /// - 後: 実行ファイルのパスの最後の部分
    fn exe_file_name(&self) -> &str {
        self.exe_path.rsplit('\\').next().unwrap_or(&self.exe_path)
    }
}

/// 終わっていないプロセスの一つ。
#[derive(Clone, Copy, Debug)]
pub(super) struct Member<'a> {
    /// プロセス ID。
    pub(super) pid: u32,
    /// 起こしたプロセスのプロセス ID。
    pub(super) parent: u32,
    /// スレッドの数。
    pub(super) threads: usize,
    /// 実行ファイルのファイルの名前。
    pub(super) name: &'a str,
}

impl<'a> Member<'a> {
    /// 核 `core` と kernel32 の状態 `kernel32` のプロセス。
    ///
    /// # 契約
    /// - 後: `core` の番号・親・スレッドの数と、`kernel32` の覚える実行ファイルの名前 @test(sake::guests childsnap::the_default_host_matches_windows)
    fn of(core: &crate::win::Core, kernel32: &'a Kernel32) -> Member<'a> {
        Member { pid: core.pid, parent: core.parent_pid, threads: core.threads.len(), name: kernel32.process_text.exe_file_name() }
    }
}

impl Windows {
    /// 実行ファイルのパスとコマンド行を置く。
    ///
    /// # 契約
    /// - 拒む: 長さや位置があふれる、システムの区画を書けない、またはコマンド行か実行ファイルの名前に既定の ANSI コードページの表に無い文字があれば `End`。区画を確保できなければ `Ok(Err(資源))` で何も覚えない
    /// - 後: コマンド行 `command`、デスクトップの名前、実行ファイルのパス `exe_path` を既定の ANSI コードページのバイトにし、0 で終えて一つの区画に置き、続けてデスクトップの名前・題・コマンド行の UTF-16 を置き、その番地を覚える @test(sake::guests exename::the_default_host_matches_windows) @test(sake::guests childproc::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 区画を確保して書いた後で、位置を求められずに止まる
    ///
    /// 篩型で絞らない: コマンド行はどの長さでも (ゲストへ写すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, String, &[u16]) -> Result<Result<(), Resource>, End>)]
    pub(in crate::win) fn place_process_text(&mut self, env: &mut Env<'_>, exe_path: String, command: &[u16]) -> Result<Result<(), Resource>, End> {
        let to_ansi = |units: &[u16]| ansi(units, self.core.code_page).ok_or(unsupported("GetCommandLineA", Kernel32Case::ExeNameNotInAnsiTable));
        let exe_units: Vec<u16> = exe_path.encode_utf16().collect();
        let exe_ansi = to_ansi(&exe_units)?;
        let mut text = to_ansi(command)?;
        text.push(0);
        let desktop_at = u32::try_from(text.len()).map_err(|_| state("コマンド行の長さ"))?;
        text.extend_from_slice(DESKTOP);
        text.push(0);
        let title_at = u32::try_from(text.len()).map_err(|_| state("コマンド行の長さ"))?;
        text.extend_from_slice(&exe_ansi);
        text.push(0);
        // UTF-16 の名前と題は 2 バイトの境に揃えて続ける。
        if text.len() % 2 != 0 {
            text.push(0);
        }
        let desktop_wide: Vec<u16> = DESKTOP.iter().map(|&byte| u16::from(byte)).collect();
        let title_wide: Vec<u16> = exe_path.encode_utf16().collect();
        let desktop_wide_at = append_wide(&mut text, &desktop_wide)?;
        let title_wide_at = append_wide(&mut text, &title_wide)?;
        let command_wide_at = append_wide(&mut text, command)?;
        let len = u32::try_from(text.len()).ok().and_then(|len| align_up(len, PAGE)).ok_or(state("コマンド行の長さ"))?;
        let block = match self.system_block(env, len)? {
            Ok(block) => block,
            Err(resource) => return Ok(Err(resource)),
        };
        abi::write_bytes(self.core.process, env, block, &text).or_fault()?.map_err(|_| state("コマンド行を書けない"))?;
        let at = |offset: u32| block.get().checked_add(offset).ok_or(state("コマンド行の位置"));
        self.kernel32.process_text = Process { exe_path, exe_ansi, command_line: block.get(), command_line_wide: at(command_wide_at)?, desktop: at(desktop_at)?, title: at(title_at)?, desktop_wide: at(desktop_wide_at)?, title_wide: at(title_wide_at)? };
        Ok(Ok(()))
    }

    /// 実行ファイルの、ゲストから見えるパス。
    ///
    /// # 契約
    /// - 後: `C:\` から始まるパス
    pub(in crate::win) fn exe_path(&self) -> &str {
        &self.kernel32.process_text.exe_path
    }

    /// 実行ファイルのファイルの名前 (パスの最後の部分)。
    ///
    /// # 契約
    /// - 後: 実行ファイルのパスの最後の部分
    pub(in crate::win) fn exe_file_name(&self) -> &str {
        self.kernel32.process_text.exe_file_name()
    }

    /// 終わっていないプロセスの、プロセス ID の順の一覧。
    ///
    /// # 契約
    /// - 後: 動いているプロセスと、終わっていない休んでいるプロセスを一つずつ、プロセス ID の順に @test(sake::guests childsnap::the_default_host_matches_windows)
    pub(super) fn running_processes(&self) -> Vec<Member<'_>> {
        let mut members = vec![Member::of(&self.core, &self.kernel32)];
        for parked in self.procs.parked.values() {
            if parked.core.exit.is_none() {
                members.push(Member::of(&parked.core, &parked.kernel32));
            }
        }
        members.sort_unstable_by_key(|member| member.pid);
        members
    }

    /// 実行ファイルのパスの UTF-16 の単位 (終わりの 0 を含めない)。
    ///
    /// # 契約
    /// - 後: 起動したときの実行ファイルのパス @test(sake::guests cmdargv::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: パスはどの長さでも (写すだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<u16>)]
    pub(in crate::win) fn exe_path_wide(&self) -> Vec<u16> {
        self.kernel32.process_text.exe_path.encode_utf16().collect()
    }

    /// 基底が `module` のモジュール (0 は実行ファイル) のパス。
    ///
    /// # 契約
    /// - 拒む: 基底が `module` の読み込んだモジュールが無ければ `None`
    /// - 後: 0 か実行ファイルの基底なら実行ファイルのパスの ANSI のバイト、そうでなければそのモジュールのパス (ASCII) のバイト
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, u32) -> Option<&[u8]>)]
    pub(in crate::win) fn module_path(&self, module: u32) -> Option<&[u8]> {
        if module == 0 || module == self.core.image_base {
            return Some(&self.kernel32.process_text.exe_ansi);
        }
        self.core.modules.iter().find(|loaded| loaded.base == module).map(|loaded| loaded.path.as_bytes())
    }
}

/// # 契約
/// - 拒む: なし
/// - 後: 置いたコマンド行の番地を返す
/// - 変える: なし
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
fn get_command_line_a(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().process_text.command_line))
}

/// # 契約
/// - 拒む: なし
/// - 後: 置いたコマンド行の UTF-16 (A 版とは別の所) の番地を返し、最後のエラーは変えない @test(sake::guests process::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
fn get_command_line_w(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().process_text.command_line_wide))
}

/// モジュールのパスの文字の幅。
#[derive(Clone, Copy, Debug)]
enum Width {
    /// ANSI のバイト (GetModuleFileNameA)。
    Ansi,
    /// UTF-16 の単位 (GetModuleFileNameW)。
    Wide,
}

/// GetModuleFileNameA・W の共通の手順。Windows (Vista 以降) と同じく、収まれば 0 で終えて長さを返し、最後のエラーを
/// 0 にする。収まらなければ `size - 1` 文字と 0 を書き、`size` と ERROR_INSUFFICIENT_BUFFER を返す。W 版は同じ数を
/// 単位で数え、パスを ANSI コードページから UTF-16 にしたもの (実行ファイルは置いた名前そのもの)。
///
/// # 契約
/// - 拒む: パスやバッファの大きさを表せなければ `End`
/// - 後: 無いモジュールは MOD_NOT_FOUND で 0。収まれば 0 で終えて書き、長さを返して最後のエラーを 0 にする。収まらなければ `size - 1` 文字と 0 を書き、`size` と INSUFFICIENT_BUFFER。書けなければ例外 @test(sake::guests process::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — バッファへ書いた後、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Width, u32, u32, u32) -> Result<Reply, End>)]
fn module_file_name(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, width: Width, module: u32, buffer: u32, size: u32) -> Result<Reply, End> {
    let image = needs::module_path(ctx, module).map(<[u8]>::to_vec);
    let table = needs::table_path(ctx, module);
    let text = match (path_source(image.is_some(), table), image, table) {
        (PathSource::Image, Some(path), _) => path,
        (PathSource::Table, _, TablePath::Known(path)) => path.as_bytes().to_vec(),
        (PathSource::Unmeasured, _, _) => return Err(unsupported(api, Kernel32Case::ImportedTablePathUnmeasured)),
        (PathSource::Missing | PathSource::Image | PathSource::Table, _, _) => return ctx.fail(WinError::MOD_NOT_FOUND, 0),
    };
    let mut units: Vec<u16> = match width {
        Width::Ansi => text.iter().map(|byte| u16::from(*byte)).collect(),
        Width::Wide if module == 0 || module == ctx.core().image_base => ctx.dll().process_text.exe_path.encode_utf16().collect(),
        Width::Wide => wide(&text, ctx.core().code_page).ok_or(state("ANSI のパスを UTF-16 にできない"))?,
    };
    let length = u32::try_from(units.len()).map_err(|_| state("パスの長さ"))?;
    let fits = length < size;
    let keep = usize::try_from(size.saturating_sub(1)).map_err(|_| state("バッファの大きさ"))?;
    let bytes = written_path(&mut units, width, fits, keep);
    if size != 0
        && let Err(reply) = ctx.write_or_raise(Va::new(buffer), &bytes)?
    {
        return Ok(reply);
    }
    if fits {
        // 成功は最後のエラーを 0 にする (guest/process.golden の module.error・modulew.error)。
        ctx.set_last_error(WinError::SUCCESS)?;
        return Ok(Reply::Return(length));
    }
    ctx.fail(WinError::INSUFFICIENT_BUFFER, size)
}

/// バッファへ書くパスのバイト: 収まらなければ `keep` 文字に切り詰め、終わりの 0 を足して、ANSI は一文字 1 バイト、
/// UTF-16 は 2 バイト (小さい方から) にする。
///
/// # 契約
/// - 後: 収まれば全ての文字と 0、収まらなければ先頭の `keep` 文字と 0 を、文字の幅のバイトで並べたもの @test(sake::guests process::the_default_host_matches_windows) @kani(module_path_written)
/// - 変える: units
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: パスはどの長さでも (切り詰めて並べるだけ)
#[flux_rs::sig(fn(&mut Vec<u16>, Width, bool, usize) -> Vec<u8>)]
fn written_path(units: &mut Vec<u16>, width: Width, fits: bool, keep: usize) -> Vec<u8> {
    if !fits {
        units.truncate(keep);
    }
    units.push(0);
    match width {
        Width::Ansi => units.iter().map(|unit| unit.to_le_bytes()).map(|[low, _]| low).collect(),
        Width::Wide => crate::guest::le_bytes(units),
    }
}

/// # 契約
/// - 拒む: パスやバッファの大きさを表せなければ `End`
/// - 後: [`module_file_name`] の ANSI のバイト @test(sake::guests process::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — バッファへ書いた後、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_module_file_name_a(ctx: &mut Ctx<'_, '_, Kernel32>, (module, buffer, size): (u32, u32, u32)) -> Result<Reply, End> {
    module_file_name(ctx, "GetModuleFileNameA", Width::Ansi, module, buffer, size)
}

/// # 契約
/// - 拒む: パスやバッファの大きさを表せなければ `End`
/// - 後: [`module_file_name`] の UTF-16 の単位 @test(sake::guests process::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — バッファへ書いた後、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_module_file_name_w(ctx: &mut Ctx<'_, '_, Kernel32>, (module, buffer, size): (u32, u32, u32)) -> Result<Reply, End> {
    module_file_name(ctx, "GetModuleFileNameW", Width::Wide, module, buffer, size)
}

/// UTF-16 の列を終わりの 0 と共にバイトの列の後ろへ足し、足した位置を返す。
///
/// # 契約
/// - 拒む: 位置が 32 ビットに収まらなければ `End`
/// - 後: 足す前の長さ (足した列の位置) @test(sake::guests modules::the_default_host_matches_windows) @kani(wide_append_layout)
/// - 変える: text
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: UTF-16 の単位は文字の値で、u16 の全ての値をとる
#[flux_rs::sig(fn(&mut Vec<u8>, &[u16]) -> Result<u32, End>)]
fn append_wide(text: &mut Vec<u8>, units: &[u16]) -> Result<u32, End> {
    let at = u32::try_from(text.len()).map_err(|_| state("コマンド行の長さ"))?;
    for unit in units {
        text.extend_from_slice(&unit.to_le_bytes());
    }
    text.extend_from_slice(&[0, 0]);
    Ok(at)
}

/// 起動の情報を書く。
///
/// # 契約
/// - 拒む: 書けなければ例外
/// - 後: cb は 68、lpDesktop と lpTitle は置いた名前とパス、dwFlags は STARTF_USESTDHANDLES、標準のハンドルは `GetStdHandle` と同じ、他は 0 @test(sake::guests modules::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn get_startup_info_a(ctx: &mut Ctx<'_, '_, Kernel32>, (info,): (u32,)) -> Result<Reply, End> {
    let names = (Va::new(ctx.dll().process_text.desktop), Va::new(ctx.dll().process_text.title));
    write_startup_info(ctx, Va::new(info), names)
}

/// 起動の情報を UTF-16 の名前で書く。
///
/// # 契約
/// - 拒む: 書けなければ例外
/// - 後: GetStartupInfoA と同じ欄で、lpDesktop と lpTitle は同じ名前とパスの UTF-16 (A 版と別の場所) @test(sake::guests modules::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn get_startup_info_w(ctx: &mut Ctx<'_, '_, Kernel32>, (info,): (Va,)) -> Result<Reply, End> {
    let names = (Va::new(ctx.dll().process_text.desktop_wide), Va::new(ctx.dll().process_text.title_wide));
    write_startup_info(ctx, info, names)
}

/// STARTUPINFOA と STARTUPINFOW の共通の形 (名前の指し先だけが違う) を書く。
///
/// # 契約
/// - 拒む: 書けなければ例外
/// - 後: cb は 68、lpDesktop と lpTitle は `names`、dwFlags は STARTF_USESTDHANDLES、標準のハンドルは `GetStdHandle` と同じ、他は 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn write_startup_info(ctx: &mut Ctx<'_, '_, Kernel32>, info: Va, (desktop, title): (Va, Va)) -> Result<Reply, End> {
    let [input, output, error] = ctx.dll().std_handles;
    let bytes = startup_record((desktop.get(), title.get()), [input.0, output.0, error.0]);
    write_record(ctx, info, &bytes)
}

/// STARTUPINFO の 68 バイト。
///
/// # 契約
/// - 後: cb は 68、lpDesktop と lpTitle は `names`、dwFlags は STARTF_USESTDHANDLES、末尾の 3 語は `handles`、他は 0 @kani(startup_record_layout)
///
/// 篩型で絞らない: 名前の番地とハンドルはゲストに見せる値で、u32 の全ての値をとる
#[flux_rs::sig(fn((u32, u32), [u32; 3]) -> [u8; 68])]
fn startup_record((desktop, title): (u32, u32), [input, output, error]: [u32; 3]) -> [u8; 68] {
    let words: [u32; 17] = [
        STARTUP_INFO_LEN,
        0,
        desktop,
        title,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        STARTF_USESTDHANDLES,
        // wShowWindow と cbReserved2 (どちらも 0)、lpReserved2。
        0,
        0,
        input,
        output,
        error,
    ];
    let mut bytes = [0; 68];
    for (chunk, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(words) {
        chunk.copy_from_slice(&word.to_le_bytes());
    }
    bytes
}

/// 返り値の無い API が受け取った構造体 `bytes` をゲストの `info` に書いて 0 を返す。
///
/// # 契約
/// - 拒む: 書けなければアクセス違反の例外
/// - 後: `info` から `bytes` を書いて 0 を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, Va, &[u8]) -> Result<Reply, End>)]
pub(super) fn write_record(ctx: &mut Ctx<'_, '_, Kernel32>, info: Va, bytes: &[u8]) -> Result<Reply, End> {
    if let Err(reply) = ctx.write_or_raise(info, bytes)? {
        return Ok(reply);
    }
    Ok(Reply::Return(0))
}

/// `SetHandleCount`: Win32 ではハンドルの数に上限が無く、渡した数をそのまま返す (guest/process.golden の handles)。
///
/// # 契約
/// - 拒む: なし
/// - 後: 渡した数 (最後のエラーは変えない) @test(sake::guests process::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
const fn set_handle_count(_: &mut Ctx<'_, '_, Kernel32>, (count,): (u32,)) -> Result<Reply, End> {
    Ok(Reply::Return(count))
}

/// # 契約
/// - 拒む: なし
/// - 後: 現在のプロセスの疑似ハンドル 0xFFFFFFFF (最後のエラーは変えない) @test(sake::guests procid::the_default_host_matches_windows)
/// - 変える: なし
const fn get_current_process(_: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(CURRENT_PROCESS))
}

/// # 契約
/// - 拒む: 終わらせる途中の失敗
/// - 後: プロセスを `code` で終わらせる答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 終わらせる途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn exit_process(ctx: &mut Ctx<'_, '_, Kernel32>, (code,): (u32,)) -> Result<Reply, End> {
    needs::exit_process(ctx, ctx.thread(), code)
}

/// SetErrorMode: プロセスのエラーモードを `mode` にし、前の値を返す。最後のエラーは変えない
/// (guest/kmisc.golden)。
///
/// # 契約
/// - 拒む: なし
/// - 後: エラーモードを `mode` にし、前の値を返す
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn set_error_mode(ctx: &mut Ctx<'_, '_, Kernel32>, (mode,): (u32,)) -> Result<Reply, End> {
    let before = ctx.dll().error_mode;
    ctx.dll_mut().error_mode = mode;
    Ok(Reply::Return(before))
}

#[cfg(kani)]
mod proofs;
