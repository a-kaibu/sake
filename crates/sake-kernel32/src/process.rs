//! プロセスの名前とコマンド行と起動の情報 (kernel32 の `GetCommandLineA`・`GetModuleFileNameA`・
//! `GetStartupInfoA`・`GetStartupInfoW`) と、プロセスの番号と終わり (`GetCurrentProcessId`・
//! `GetCurrentProcess`・`ExitProcess`)。
//!
//! 実行ファイルは記憶域の根に置いたことにする: パスは `C:\<名前>`、コマンド行は `"C:\<名前>"` に
//! 空白一つと引数を続けたもの ([`crate::run::Program::command_line`])。コマンド行はプロセスを作るときに
//! システムの範囲へ一度だけ置き、`GetCommandLineA` はいつも同じ指し先を返す (guest/process.golden)。
//!
//! 起動の情報は、親が標準のハンドルを渡して (STARTF_USESTDHANDLES) 作ったプロセスのもの: デスクトップは
//! "WinSta0\Default"、題は実行ファイルのパス、標準のハンドルは `GetStdHandle` と同じ、他は 0
//! (guest/modules.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake_kernel32_core::process::{Startup, Width, module_path, startup_record};
use sake::win::leaf::Requests;
use sake::win::args::{DataLength, ExitNumber, Hinstance};
use sake::win::cases::Kernel32Case;
use sake::guest::Va;
use sake::win::api::{Api, CURRENT_PROCESS, api, unsupported};
use sake::win::kernel32::codepage::wide;
use sake::win::error::WinError;
use sake::win::{Reply, state};
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::kernel32::{Kernel32, needs};
use crate::dynamic::paths::{PathSource, path_source};
use sake::win::kernel32::dynamic::TablePath;
use sake::win::kernel32::process::{Started, USE_STD_HANDLES};

/// プロセスの名前とコマンド行の関数。
pub static APIS: [Api; 9] = [
    api!(Kernel32, "GetCommandLineA", portable get_command_line_a),
    api!(Kernel32, "GetCommandLineW", portable get_command_line_w),
    api!(Kernel32, "GetModuleFileNameA", portable get_module_file_name_a),
    api!(Kernel32, "GetModuleFileNameW", portable get_module_file_name_w),
    api!(Kernel32, "GetStartupInfoA", get_startup_info_a),
    api!(Kernel32, "GetStartupInfoW", get_startup_info_w),
    api!(Kernel32, "SetHandleCount", set_handle_count),
    api!(Kernel32, "GetCurrentProcess", portable get_current_process),
    api!(Kernel32, "ExitProcess", exit_process),
];

/// 置いたコマンド行の番地を返す。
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
    let units: Vec<u16> = match width {
        Width::Ansi => text.iter().map(|byte| u16::from(*byte)).collect(),
        Width::Wide if module == 0 || module == ctx.core().image_base => ctx.dll().process_text.exe_path.encode_utf16().collect(),
        Width::Wide => wide(&text, ctx.core().code_page).ok_or(state("ANSI のパスを UTF-16 にできない"))?,
    };
    let written = module_path(units, width, size).ok_or(state("パスの長さ"))?;
    if size != 0
        && let Err(reply) = ctx.write_or_raise(Va::new(buffer), &written.bytes)?
    {
        return Ok(reply);
    }
    if let Some(length) = written.length {
        // 成功は最後のエラーを 0 にする (guest/process.golden の module.error・modulew.error)。
        ctx.set_last_error(WinError::SUCCESS)?;
        return Ok(Reply::Return(length));
    }
    ctx.fail(WinError::INSUFFICIENT_BUFFER, size)
}

/// # 契約
/// - 拒む: パスやバッファの大きさを表せなければ `End`
/// - 後: [`module_file_name`] の ANSI のバイト @test(sake::guests process::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — バッファへ書いた後、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hinstance, Va, DataLength)) -> Result<Reply, End>)]
fn get_module_file_name_a(ctx: &mut Ctx<'_, '_, Kernel32>, (module, buffer, size): (Hinstance, Va, DataLength)) -> Result<Reply, End> {
    module_file_name(ctx, "GetModuleFileNameA", Width::Ansi, module.0, buffer.get(), size.0)
}

/// # 契約
/// - 拒む: パスやバッファの大きさを表せなければ `End`
/// - 後: [`module_file_name`] の UTF-16 の単位 @test(sake::guests process::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — バッファへ書いた後、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hinstance, Va, DataLength)) -> Result<Reply, End>)]
fn get_module_file_name_w(ctx: &mut Ctx<'_, '_, Kernel32>, (module, buffer, size): (Hinstance, Va, DataLength)) -> Result<Reply, End> {
    module_file_name(ctx, "GetModuleFileNameW", Width::Wide, module.0, buffer.get(), size.0)
}

/// UTF-16 の列を終わりの 0 と共にバイトの列の後ろへ足し、足した位置を返す。
///
/// 起動の情報を書く。
///
/// # 契約
/// - 拒む: 書けなければ例外
/// - 後: cb は 68、lpDesktop と lpTitle は置いた名前とパス、dwFlags は STARTF_USESTDHANDLES、標準のハンドルは `GetStdHandle` と同じ、他は 0 @test(sake::guests modules::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn get_startup_info_a(ctx: &mut Ctx<'_, '_, Kernel32>, (info,): (Va,)) -> Result<Reply, End> {
    let names = (Va::new(ctx.dll().process_text.desktop), Va::new(ctx.dll().process_text.title));
    write_startup_info(ctx, info, names)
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
fn write_startup_info(ctx: &mut Ctx<'_, '_, Kernel32>, info: Va, (desktop, title): (Va, Va)) -> Result<Reply, End> {
    let [input, output, error] = ctx.dll().std_handles;
    let Started { flags, show } = ctx.dll().started.absent(Absent::Unset, Started { flags: USE_STD_HANDLES, show: 0 });
    let bytes = startup_record(Startup { desktop: desktop.get(), title: title.get(), input: input.0, output: output.0, error: error.0, flags, show });
    write_record(ctx, info, &bytes)
}

/// 返り値の無い API が受け取った構造体 `bytes` をゲストの `info` に書いて 0 を返す。
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, Va, &[u8]) -> Result<Reply, End>)]
pub fn write_record(ctx: &mut Ctx<'_, '_, Kernel32>, info: Va, bytes: &[u8]) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (DataLength,)) -> Result<Reply, End>)]
const fn set_handle_count(_: &mut Ctx<'_, '_, Kernel32>, (count,): (DataLength,)) -> Result<Reply, End> {
    Ok(Reply::Return(count.0))
}

/// # 契約
/// - 拒む: なし
/// - 後: 現在のプロセスの疑似ハンドル 0xFFFFFFFF (最後のエラーは変えない) @test(sake::guests procid::the_default_host_matches_windows)
/// - 変える: なし
const fn get_current_process(_: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(CURRENT_PROCESS))
}

/// プロセスを `code` で終わらせる答え。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Requests, (ExitNumber,)) -> Result<Reply, End>)]
fn exit_process(ctx: &mut Ctx<'_, '_, Kernel32>, requests: Requests<'_, '_>, (code,): (ExitNumber,)) -> Result<Reply, End> {
    needs::exit_process(ctx, requests, code.0)
}
