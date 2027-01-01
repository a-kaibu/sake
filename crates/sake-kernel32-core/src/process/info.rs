//! プロセスの名前とコマンド行と起動の情報 (kernel32 の `GetCommandLineA`・`GetModuleFileNameA`・
//! `GetStartupInfoA`・`GetStartupInfoW`) と、`GetCurrentProcess`・`SetHandleCount`。
//!
//! 実行ファイルは記憶域の根に置いたことにする: パスは `C:\<名前>`、コマンド行は `"C:\<名前>"` に
//! 空白一つと引数を続けたもの。コマンド行はプロセスを作るときにシステムの範囲へ一度だけ置き、
//! `GetCommandLineA` はいつも同じ指し先を返す (guest/process.golden)。
//!
//! 起動の情報は、親が標準のハンドルを渡して (STARTF_USESTDHANDLES) 作ったプロセスのもの: デスクトップは
//! "WinSta0\Default"、題は実行ファイルのパス、標準のハンドルは `GetStdHandle` と同じ、他は 0
//! (guest/modules.golden)。

#[cfg(test)]
mod tests;

use sake_winapi::encoding::Encoding;
use sake_winapi::guest::Short;
use sake_winapi::args::{DataLength, Hinstance};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::StartupInfoOut;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use crate::cases::Kernel32Case;
use crate::codepage::{CodePage, wide};
use crate::process::{Startup, module_path, startup_record, wide_startup_record};
use crate::thread::access::CURRENT_PROCESS;

/// 読み込んだ表の DLL としてのパス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TablePath<'a> {
    /// Windows が覚えているパス。
    Known(&'a str),
    /// import に書かれた DLL で、パスを測っていない。
    Unmeasured,
    /// 読み込んだ表の DLL のハンドルでない。
    NotTable,
}

/// GetModuleFileNameA が書くパスの出どころ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathSource<'a> {
    /// 実行ファイルかゲストの DLL のパス。
    Image(&'a [u8]),
    /// 表の DLL の、Windows が覚えているパス。
    Table(&'a str),
    /// 表の DLL のパスを測っていない。
    Unmeasured,
    /// どのモジュールでもない (ERROR_MOD_NOT_FOUND)。
    Missing,
}

/// GetModuleFileNameA が書くパスの出どころを決める。
///
/// # 契約
/// - 後: 実行ファイルかゲストの DLL のパスがあればそれ、無ければ表の DLL のパス (測っていなければ測っていない)、どれでもなければ無い @kani(module_path_sources) @test(the_image_path_wins_over_the_table)
#[must_use]
pub const fn path_source<'a>(image: Option<&'a [u8]>, table: TablePath<'a>) -> PathSource<'a> {
    match (image, table) {
        (Some(path), _) => PathSource::Image(path),
        (None, TablePath::Known(path)) => PathSource::Table(path),
        (None, TablePath::Unmeasured) => PathSource::Unmeasured,
        (None, TablePath::NotTable) => PathSource::Missing,
    }
}

/// プロセスの名前と起動の情報の触る所。
pub trait ProcessFacts {
    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;
    /// 置いたコマンド行の番地 (ANSI, UTF-16)。
    fn command_lines(&self) -> CommandLines;
    /// 基底 `module` (0 は実行ファイル) のイメージのパス。
    fn image_path(&self, module: Hinstance) -> Option<Short<u8>>;
    /// ハンドル `module` の読み込んだ表の DLL としてのパス。
    fn table_path(&self, module: Hinstance) -> TablePath<'_>;
    /// 実行ファイルの基底。
    fn image_base(&self) -> u32;
    /// 実行ファイルのパス。
    fn exe_path(&self) -> &str;
    /// 既定の ANSI コードページ。
    fn code_page(&self) -> CodePage;
    /// 起動の情報の欄。`width` の文字のデスクトップと題を指す。
    fn startup(&self, width: Encoding) -> Startup;
}

/// 置いたコマンド行の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandLines {
    /// ANSI。
    pub narrow: u32,
    /// UTF-16。
    pub wide: u32,
}

/// `GetCommandLineA()`。
///
/// # Errors
/// 無し。
pub fn get_command_line_a(state: &mut dyn ProcessFacts, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(state.command_lines().narrow))
}

/// `GetCommandLineW()`。
///
/// # Errors
/// 無し。
pub fn get_command_line_w(state: &mut dyn ProcessFacts, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(state.command_lines().wide))
}

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// `GetModuleFileName` の共通の手順。
fn module_file_name(state: &mut dyn ProcessFacts, width: Encoding, (module, buffer, size): (Hinstance, Va, DataLength)) -> Result<Answer, Halt> {
    let image = state.image_path(module);
    let text = match path_source(image.as_deref(), state.table_path(module)) {
        PathSource::Image(path) => Short::from_slice(path),
        PathSource::Table(path) => Short::from_slice(path.as_bytes()),
        PathSource::Unmeasured => return Err(refused(Kernel32Case::ImportedTablePathUnmeasured)),
        PathSource::Missing => return Ok(Answer::fail(WinError::MOD_NOT_FOUND, 0)),
    };
    let units: Short<u16> = match width {
        Encoding::Ansi => text.iter().map(|byte| u16::from(*byte)).collect(),
        Encoding::Wide if module.0 == 0 || module.0 == state.image_base() => state.exe_path().encode_utf16().collect(),
        Encoding::Wide => wide(&text, state.code_page()).map(Short::from_vec).ok_or(Halt::Broken(sake_core::end::Broken::State("ANSI のパスを UTF-16 にできない")))?,
    };
    let written = module_path(&units, width, size.0).ok_or(Halt::Broken(sake_core::end::Broken::State("パスの長さ")))?;
    if size.0 != 0 {
        state.guest().write(buffer, &written.bytes)?;
    }
    Ok(match written.length {
        Some(length) => Answer { error: Some(WinError::SUCCESS), ..Answer::new(length) },
        None => Answer::fail(WinError::INSUFFICIENT_BUFFER, size.0),
    })
}

/// `GetModuleFileNameA(モジュール, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: 測っていないパスの表の DLL は扱わない
/// - 後: 入れ物に収まれば書いて長さ、収まらなければ切り詰めて書き ERROR_INSUFFICIENT_BUFFER。どのモジュールでもなければ ERROR_MOD_NOT_FOUND @test(the_module_name_fits_or_is_cut) @test(sake::guests process::the_default_host_matches_windows)
///
/// # Errors
/// 測っていないパス、書けない入れ物。
pub fn get_module_file_name_a(state: &mut dyn ProcessFacts, args: (Hinstance, Va, DataLength)) -> Result<Answer, Halt> {
    module_file_name(state, Encoding::Ansi, args)
}

/// `GetModuleFileNameW(モジュール, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: [`get_module_file_name_a`] と同じ
/// - 後: UTF-16 の [`get_module_file_name_a`] @test(the_module_name_fits_or_is_cut) @test(sake::guests wideenv::the_default_host_matches_windows)
///
/// # Errors
/// [`get_module_file_name_a`] と同じ。
pub fn get_module_file_name_w(state: &mut dyn ProcessFacts, args: (Hinstance, Va, DataLength)) -> Result<Answer, Halt> {
    module_file_name(state, Encoding::Wide, args)
}

/// `GetStartupInfo` の共通の手順。
fn startup_info(state: &mut dyn ProcessFacts, width: Encoding, info: StartupInfoOut) -> Result<Answer, Halt> {
    let startup = state.startup(width);
    let bytes = match info.width() {
        Word::Narrow => startup_record(startup).to_vec(),
        Word::Wide => wide_startup_record(startup).into_iter().flat_map(u64::to_le_bytes).collect(),
    };
    state.guest().write(info.at(), &bytes)?;
    Ok(Answer::new(0))
}

/// `GetStartupInfoA(構造)`。
///
/// # Errors
/// 書けない構造。
pub fn get_startup_info_a(state: &mut dyn ProcessFacts, (info,): (StartupInfoOut,)) -> Result<Answer, Halt> {
    startup_info(state, Encoding::Ansi, info)
}

/// `GetStartupInfoW(構造)`。
///
/// # Errors
/// 書けない構造。
pub fn get_startup_info_w(state: &mut dyn ProcessFacts, (info,): (StartupInfoOut,)) -> Result<Answer, Halt> {
    startup_info(state, Encoding::Wide, info)
}

/// `SetHandleCount(数)` は受け取った数を返す。
///
/// # Errors
/// 無し。
pub const fn set_handle_count(_: Guest<'_>, (count,): (DataLength,)) -> Result<Answer, Halt> {
    Ok(Answer::new(count.0))
}

/// `GetCurrentProcess()` は疑似ハンドル。
///
/// # Errors
/// 無し。
pub const fn get_current_process(_: Guest<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(CURRENT_PROCESS.0))
}

#[cfg(kani)]
mod proofs {
    use super::{PathSource, TablePath, path_source};

    /// ゲストのイメージのパスを先に使い、表の DLL のパスは測ったものだけを書く。
    #[kani::proof]
    #[kani::unwind(1)]
    fn module_path_sources() {
        let image: Option<&[u8]> = kani::any::<bool>().then_some(&b"C:"[..]);
        let table = match kani::any::<u8>() % 3 {
            0 => TablePath::Known("C:"),
            1 => TablePath::Unmeasured,
            _ => TablePath::NotTable,
        };
        match path_source(image, table) {
            PathSource::Image(_) => assert!(image.is_some()),
            PathSource::Table(_) => assert!(image.is_none() && matches!(table, TablePath::Known(_))),
            PathSource::Unmeasured => assert!(image.is_none() && table == TablePath::Unmeasured),
            PathSource::Missing => assert!(image.is_none() && table == TablePath::NotTable),
        }
    }
}
