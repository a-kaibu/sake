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

use sake_kernel32_core::console::Console;
use sake_kernel32_core::process::toolhelp::taking::Member;
use sake_kernel32_core::memory::regions::Region;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_kernel32_core::process::append_wide;
use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::kernel32::codepage::ansi;
use crate::win::{Env, PAGE, Windows, state};
use crate::end::End;
use crate::guest::align_up;
use kome::Resource;
use crate::win::kernel32::Kernel32;

/// 起動の情報のデスクトップの名前。
const DESKTOP: [u8; 15] = *b"WinSta0\\Default";

/// プロセスの名前とコマンド行。
#[derive(Debug, Default, Save)]
pub struct Process {
    /// 実行ファイルのパス。
    pub exe_path: String,
    /// 実行ファイルのパスの、既定の ANSI コードページのバイト (GetModuleFileNameA が書くもの)。
    pub exe_ansi: Vec<u8>,
    /// ゲストのメモリに置いたコマンド行 (0 で終わる)。
    pub command_line: u32,
    /// 同じコマンド行の UTF-16 (0 の語で終わる。GetCommandLineW が返す、A 版とは別の場所)。
    pub command_line_wide: u32,
    /// ゲストのメモリに置いたデスクトップの名前と題 (どちらも 0 で終わる)。
    pub desktop: u32,
    /// lpTitle (ANSI) の番地。
    pub title: u32,
    /// 同じ名前と題の UTF-16 (どちらも 0 の語で終わる。GetStartupInfoW が渡す、A 版とは別の場所)。
    pub desktop_wide: u32,
    /// lpTitle (UTF-16) の番地。
    pub title_wide: u32,
}

impl Process {
    /// 実行ファイルのパスの UTF-16 の単位。
    #[must_use]
    pub fn exe_units(&self) -> Vec<u16> {
        self.exe_path.encode_utf16().collect()
    }

    /// 実行ファイルのファイルの名前 (パスの最後の部分)。
    fn exe_file_name(&self) -> &str {
        self.exe_path.rsplit('\\').next().absent(Absent::Empty, &self.exe_path)
    }
}

/// 核 `core` と kernel32 の状態 `kernel32` のプロセス。
///
/// # 契約
/// - 後: `core` の番号・親・スレッドの数と、`kernel32` の覚える種類の優先度と実行ファイルの名前 @test(sake::guests childsnap::the_default_host_matches_windows)
fn member<'a>(core: &crate::win::Core, kernel32: &'a Kernel32) -> Member<'a> {
    Member { pid: core.pid, parent: core.parent_pid, threads: core.threads.len(), priority: kernel32.settings.class.base(), name: kernel32.process_text.exe_file_name() }
}

impl Windows {
    /// 実行ファイルのパスとコマンド行を置く。
    ///
    /// # 契約
    /// - 拒む: 長さや位置があふれる、システムの区画を書けない、またはコマンド行か実行ファイルの名前に既定の ANSI コードページの表に無い文字があれば `End`。区画を確保できなければ `Ok(Err(資源))` で何も覚えない
    /// - 後: コマンド行 `command`、デスクトップの名前、実行ファイルのパス `exe_path` を既定の ANSI コードページのバイトにし、0 で終えて一つの区画に置き、続けてデスクトップの名前・題・コマンド行の UTF-16 を置き、その番地を覚える @test(sake::guests exename::the_default_host_matches_windows) @test(sake::guests childproc::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — 区画を確保して書いた後で、位置を求められずに止まる
    #[flux_rs::spec(fn(&mut Self, &mut Env, String, &[u16]) -> Result<Result<(), Resource>, End>)]
    pub(in crate::win) fn place_process_text(&mut self, env: &mut Env<'_>, exe_path: String, command: &[u16]) -> Result<Result<(), Resource>, End> {
        let to_ansi = |units: &[u16]| ansi(units, self.core.code_page).ok_or(unsupported("GetCommandLineA", Kernel32Case::ExeNameNotInAnsiTable));
        let exe_units: Vec<u16> = exe_path.encode_utf16().collect();
        let exe_ansi = to_ansi(&exe_units)?;
        let mut text = to_ansi(command)?;
        text.push(0);
        let desktop_at = u32::try_from(text.len()).map_err(|_| state("コマンド行の長さ"))?;
        text.extend_from_slice(&DESKTOP);
        text.push(0);
        let title_at = u32::try_from(text.len()).map_err(|_| state("コマンド行の長さ"))?;
        text.extend_from_slice(&exe_ansi);
        text.push(0);
        // UTF-16 の名前と題は 2 バイトの境に揃えて続ける。
        if !text.len().is_multiple_of(2) {
            text.push(0);
        }
        let desktop_wide_at = append_wide(&mut text, DESKTOP.iter().copied().map(u16::from)).ok_or(state("コマンド行の長さ"))?;
        let title_wide_at = append_wide(&mut text, exe_units.iter().copied()).ok_or(state("コマンド行の長さ"))?;
        let command_wide_at = append_wide(&mut text, command.iter().copied()).ok_or(state("コマンド行の長さ"))?;
        let len = u32::try_from(text.len()).ok().and_then(|len| align_up(len, sake_mem::guest::To(PAGE))).ok_or(state("コマンド行の長さ"))?;
        let block = match self.system_block(env, len)? {
            Ok(block) => block,
            Err(resource) => return Ok(Err(resource)),
        };
        abi::write_bytes(self.core.process, env, block, &text).or_fault()?.map_err(|_| state("コマンド行を書けない"))?;
        let at = |offset: u32| Region { base: block.get(), len: offset }.end().ok_or(state("コマンド行の位置"));
        self.own.kernel32.process_text = Process { exe_path, exe_ansi, command_line: block.get(), command_line_wide: at(command_wide_at)?, desktop: at(desktop_at)?, title: at(title_at)?, desktop_wide: at(desktop_wide_at)?, title_wide: at(title_wide_at)? };
        Ok(Ok(()))
    }

    /// 実行ファイルの、ゲストから見えるパス。
    pub(in crate::win) fn exe_path(&self) -> &str {
        &self.own.kernel32.process_text.exe_path
    }

    /// 実行ファイルのファイルの名前 (パスの最後の部分)。
    #[must_use]
    pub fn exe_file_name(&self) -> &str {
        self.own.kernel32.process_text.exe_file_name()
    }

    /// 終わっていないプロセスの、プロセス ID の順の一覧。
    ///
    /// # 契約
    /// - 後: 動いているプロセスと、終わっていない休んでいるプロセスを一つずつ、プロセス ID の順に @test(sake::guests childsnap::the_default_host_matches_windows)
    pub(super) fn running_processes(&self) -> Vec<Member<'_>> {
        let mut members = vec![member(&self.core, &self.own.kernel32)];
        for parked in self.procs.parked.values() {
            if parked.core.exit.is_none() {
                members.push(member(&parked.core, &parked.own.kernel32));
            }
        }
        members.sort_unstable_by_key(|member| member.pid);
        members
    }

    /// 番号 `pid` の終わっていないプロセスの、子に継がせるコンソールの状態。
    ///
    /// # 契約
    /// - 後: 動いているプロセスか終わっていない休んでいるプロセスがあれば、その状態の [`Console::inherited`] @test(sake::guests concalls::the_default_host_matches_windows)
    pub(super) fn console_of_pid(&self, pid: u32) -> Option<Console> {
        if self.core.pid == pid {
            return Some(self.own.kernel32.console.inherited());
        }
        for parked in self.procs.parked.values() {
            if parked.core.exit.is_none() && parked.core.pid == pid {
                return Some(parked.own.kernel32.console.inherited());
            }
        }
        None
    }

    /// 実行ファイルのパスの UTF-16 の単位 (終わりの 0 を含めない)。
    ///
    /// # 契約
    /// - 後: 起動したときの実行ファイルのパス @test(sake::guests cmdargv::the_default_host_matches_windows)
    #[must_use]
    pub fn exe_path_wide(&self) -> Vec<u16> {
        self.own.kernel32.process_text.exe_path.encode_utf16().collect()
    }

    /// 基底が `module` のモジュール (0 は実行ファイル) のパス。
    #[must_use]
    pub fn module_path(&self, module: u32) -> Option<&[u8]> {
        if module == 0 || module == self.core.image_base {
            return Some(&self.own.kernel32.process_text.exe_ansi);
        }
        self.core.modules.iter().find(|loaded| loaded.base == module).map(|loaded| loaded.path.as_bytes())
    }
}

/// 起こした側の決めた起動の情報。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Started {
    /// STARTUPINFO の dwFlags。
    pub flags: u32,
    /// STARTUPINFO の wShowWindow。
    pub show: u16,
}

/// 標準ハンドルを渡された起動の情報の旗 (STARTF_USESTDHANDLES)。外から起こした最初のプロセスもこれ。
pub const USE_STD_HANDLES: u32 = 0x100;

