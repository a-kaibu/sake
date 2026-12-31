//! 子のプロセス (kernel32 の `CreateProcessA`・`GetExitCodeProcess`)。
//!
//! Windows 実機 (808、guest/childproc.golden) で測った規則:
//! - `CreateProcessA(NULL, コマンド行, NULL, NULL, FALSE, 0, NULL, NULL, &si{cb}, &pi)` は TRUE を返して最後のエラーを 0 にし、
//!   PROCESS_INFORMATION のプロセスとスレッドのハンドルと二つの ID をどれも 0 でない値で書く。子のプロセス ID は自分と違う。
//! - 子が動いている間の `GetExitCodeProcess` は TRUE で STILL_ACTIVE (0x103) を書き、最後のエラーを変えない。終わった後は
//!   子の終了コード (プロセスもスレッドも `ExitProcess` の値)。プロセスとスレッドのハンドルの待機は終われば WAIT_OBJECT_0。
//! - 無い実行ファイルは FALSE で ERROR_FILE_NOT_FOUND、PROCESS_INFORMATION は書かない。
//!
//! 実行ファイルの名前はコマンド行の先頭の語: `"` で始まれば次の `"` まで、他は空白かタブまで。引用符の無い名前に
//! 空白があれば、Windows の文書のとおり空白の前までを短い順に試し、最後に全体を試す。最後の部分に拡張子が無ければ
//! `.exe` を足す。区切りもドライブも無い名前は、親の実行ファイルのディレクトリ・現在のディレクトリ・32 ビットの
//! システムのディレクトリ・16 ビットのシステムのディレクトリ・Windows のディレクトリ・`PATH` のディレクトリの順に探す
//! (Windows の文書の順)。
//!
//! 子は親の現在のディレクトリと環境を受け継ぐ。継承を真にすると、継承の印のあるハンドルを同じ数値で継ぎ、標準ハンドルは
//! STARTF_USESTDHANDLES の指定、無ければ親の値になる。偽なら何も継がない (guest/childpipe.golden)。アプリケーションの名前は
//! 現在のディレクトリから読み、探さず拡張子も足さない。測っていない引数 (セキュリティの属性、作成の旗、環境、ディレクトリ、
//! STARTUPINFO の他の欄) と、パイプ・コンソール・NUL の他のハンドルの継承は `Unsupported`。

#[cfg(kani)]
mod proofs;
pub mod shell;

pub use sake_kernel32_core::handles::{ChildProcess, ChildThread};
use sake_save::Save;
use kome::{IoId, ProcessId};

use crate::end::End;
use crate::guest::Va;
use sake_winapi::portable::ShellExecuteAt;
use crate::win::abi::{self, Guest};
use crate::win::cases::Kernel32Case;
use crate::win::kernel32::Kernel32;
use crate::win::state;

/// 読み込み中の子の実行ファイル (要求の番号ごと、[`crate::win::Whole::Image`])。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Launch {
    /// 子に見せる実行ファイルのパス (`C:\` から)。
    pub exe_path: String,
    /// 子のコマンド行 (既定の ANSI コードページから UTF-16 にしたもの)。
    pub command: Vec<u16>,
    /// 起こし終えたときの答え方。
    pub answer: Answer,
    /// 管理者に上げて起こすか (ShellExecuteExA の動詞 runas)。
    pub elevated: bool,
    /// 子に渡すハンドル。
    pub handover: Handover,
    /// 子の現在のディレクトリ (`None` なら親のもの)。
    pub directory: Option<crate::host::HostPath>,
    /// 子の起動の情報の表示の指定 (`ShellExecute` の nShow と `WinExec` の引数。`None` なら指定なし)。
    pub show: Option<u16>,
}

/// 子に渡すハンドル: CreateProcessA の継承と、STARTUPINFO の標準ハンドル。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Handover {
    /// 継承の印のあるハンドルを子に継ぐか。
    pub inherit: bool,
    /// STARTF_USESTDHANDLES の標準入力・出力・エラー。
    pub streams: Option<[u32; 3]>,
}

/// 子を起こし終えたときの、親への答え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Answer {
    /// `CreateProcessA`: PROCESS_INFORMATION をこの番地へ書く。
    Process(Va),
    /// `ShellExecuteExA`: SHELLEXECUTEINFOA (この番地) の hInstApp と hProcess を書く。
    Shell(ShellExecuteAt),
    /// `ShellExecuteExW`: SHELLEXECUTEINFOW (この番地) の hInstApp と hProcess を書く。
    ShellWide(ShellExecuteAt),
    /// `ShellExecuteA`: 0x2A を返し、子のハンドルは残さない。
    Instance,
    /// `ShellExecuteW`: 0x2A を返し、子のハンドルは残さない。
    InstanceWide,
    /// `WinExec`: 33 を返し、子のハンドルは残さない。
    Exec,
    /// `CreateProcessW`: PROCESS_INFORMATION をこの番地へ書く。
    WideProcess(Va),
}

impl Answer {
    /// 起こすのを頼んだ関数の名前 (止めるときに使う)。
    #[must_use]
    pub const fn api(self) -> &'static str {
        match self {
            Self::Process(_) => "CreateProcessA",
            Self::Shell(_) => "ShellExecuteExA",
            Self::ShellWide(_) => "ShellExecuteExW",
            Self::Instance => "ShellExecuteA",
            Self::InstanceWide => "ShellExecuteW",
            Self::Exec => "WinExec",
            Self::WideProcess(_) => "CreateProcessW",
        }
    }
}

/// STARTF_USESHOWWINDOW (WinExec の子の起動の情報の旗)。
pub(in crate::win) const SHOW_GIVEN: u32 = 1;

/// WinExec が成功で返す値 (guest/procw.golden の exec)。
pub(in crate::win) const EXEC_STARTED: u32 = 33;

/// 子のプロセスの PROCESS_INFORMATION を書く。
///
/// # 契約
/// - 拒む: 書けなければ (呼び出しのときは読めた) `CreateProcessA` の `Unsupported`。kome の失敗は `End`
/// - 後: プロセスのハンドル・スレッドのハンドル・プロセス ID・スレッド ID を `information` へ書く (guest/childproc.golden の create.*) @test(sake::guests childproc::the_default_host_matches_windows)
#[flux_rs::spec(fn(ProcessId, &mut crate::win::Env, Va, [u32; 4]) -> Result<(), End>)]
pub(in crate::win) fn write_information(process: ProcessId, env: &mut crate::win::Env<'_>, information: Va, values: [u32; 4]) -> Result<(), End> {
    let mut bytes = Vec::with_capacity(16);
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    abi::write_bytes(process, env, information, &bytes).or_unsupported("CreateProcessA", Kernel32Case::UnwritableProcessInformation)
}

/// 読み込み中の実行ファイルの、覚えた起動の内容を外す。
pub(in crate::win) fn take_launch(kernel32: &mut Kernel32, io: IoId) -> Result<Launch, End> {
    kernel32.launches.remove(&io).ok_or(state("覚えていない実行ファイルの読み込み"))
}

