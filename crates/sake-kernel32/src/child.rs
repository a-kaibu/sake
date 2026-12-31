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
mod dirs;
mod shown;

use dirs::search_dirs;
pub use dirs::{standard_dirs, system_dirs};
pub use shown::{Shown, shell_launch};

use core::fmt::Debug;

use sake::end::End;
use sake::guest::Va;
use sake::host::HostPath;
use sake::text::Wtf8;
use sake::win::{Pending, Reply, Whole, state};
use sake::win::api::{Api, CURRENT_PROCESS, FALSE, api, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::{STILL_ACTIVE, WinError};
use sake::win::handles::{Handle, Object};
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::child::{Answer, Handover, Launch};
use sake::win::kernel32::file::{Started, Unstarted, Writers, read_whole};
use sake::win::kernel32::path::{PathError, resolve};
use sake::win::leaf::Requests;
use sake::win::step::{Arrived, Carried, Guest, Keep, Port};
use sake_kernel32_core::launch::calls::{CreateProcessA, CreateProcessW, Spawn, Spawner, Spawns, WinExec};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use crate::names::name_page;

/// 子のプロセスの関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "CreateProcessA", step(spawner, via Launcher) Spawns<CreateProcessA>),
    api!(Kernel32, "CreateProcessW", step(spawner, via Launcher) Spawns<CreateProcessW>),
    api!(Kernel32, "WinExec", step(spawner, via Launcher) Spawns<WinExec>),
    api!(Kernel32, "GetExitCodeProcess", portable get_exit_code_process),
];

/// 起こし方: 管理者に上げるか、子に渡すハンドル、子の現在のディレクトリ (`None` なら親のもの)、表示の指定。
#[derive(Clone, Debug)]
pub(crate) struct Given {
    pub(crate) elevated: bool,
    pub(crate) handover: Handover,
    pub(crate) directory: Option<HostPath>,
    pub(crate) show: Option<u16>,
}

/// 見つけた実行ファイル `path` の読み込みを出す。読み終えたら子を起こして `answer` の形で答える
/// ([`sake::win::Windows::launch_settled`])。
///
/// # 契約
/// - 拒む: 空の実行ファイル、開けない・共有できない・4 GiB を超える実行ファイル、読み込みを出せない、対にならないサロゲートの
///   ある道筋、有るファイルなのにコマンド行が無い (`None`、ShellExecuteExA の引数の無い呼び出し) (どれも測っていない) なら `api` の
///   `Unsupported`。kome の失敗は `End`
/// - 後: 無いファイルか無いディレクトリなら `None` (何もしない)。他は読み込みを出して起動の内容を覚え、スレッドを止める答え
///   @test(sake::guests childproc::the_default_host_matches_windows) @test(sake::guests runas::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &HostPath, Option<&[u16]>, Answer, Given) -> Result<Option<Reply>, End>)]
pub(crate) fn start_launch(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, path: &HostPath, command: Option<&[u16]>, answer: Answer, given: Given) -> Result<Option<Reply>, End> {
    let Given { elevated, handover, directory, show } = given;
    match read_whole(ctx, path, Writers::Allowed)? {
        // 無いファイルと無いディレクトリは次の候補を探す。
        Ok(Started::Missing) | Err(Unstarted::NoDirectory) => Ok(None),
        Ok(Started::Reading(io, file)) => {
            let Some(command) = command else {
                return Err(unsupported(api, Kernel32Case::UnmeasuredExecuteFile));
            };
            // 名前は ANSI から変えたものなので、対にならないサロゲートは入らない。
            let parts: Option<Vec<&str>> = path.parts().iter().map(Wtf8::as_str).collect();
            let exe_path = format!("C:\\{}", parts.ok_or(unsupported(api, Kernel32Case::UnpairedSurrogate))?.join("\\"));
            ctx.dll_mut().launches.insert(io, Launch { exe_path, command: command.to_vec(), answer, elevated, handover, directory, show });
            Ok(Some(Reply::Block(Pending::Whole { io, file, reader: Whole::Image, answer: None })))
        }
        Ok(Started::Empty) => Err(unsupported(api, Kernel32Case::EmptyExecutable)),
        Err(Unstarted::Unopenable | Unstarted::Shared | Unstarted::TooLarge | Unstarted::NoResources) => Err(unsupported(api, Kernel32Case::UnopenableExecutable)),
    }
}

/// `CreateProcess` と `WinExec` の起こす頼みの運び手。
pub(crate) struct Launcher;

impl Port<Kernel32, Spawn> for Launcher {
    fn carry<N: Save + Clone + Debug + 'static>(spawn: Spawn, ctx: &mut Ctx<'_, '_, Kernel32>, _: &mut Requests<'_, '_>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        let api = keep.api();
        match launch(ctx, api, spawn)? {
            Some(reply) => Ok(Carried::Later(reply)),
            None => Ok(Carried::Now((), keep)),
        }
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("子を起こす頼みに、待ちの知らせは届かない"))
    }
}

/// 起こす頼み `spawn` の名前を順に探し、見つけた実行ファイルの読み込みを出す。どこにも無ければ `None`。
///
/// # 契約
/// - 拒む: 測っていない道筋と、[`start_launch`] の拒むもの、ANSI に直せない名前
/// - 後: 見つかれば [`start_launch`] の答え @test(sake::guests childproc::the_default_host_matches_windows) @test(sake::guests procw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
fn launch(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, spawn: Spawn) -> Result<Option<Reply>, End> {
    let Spawn { application, names, command, answer, handover, show } = spawn;
    let given = Given { elevated: false, handover, directory: None, show };
    if let Some(name) = application {
        return application_launch(ctx, api, &name, &command, answer, given);
    }
    for name in names {
        let name = name.ok_or(unsupported(api, Kernel32Case::NameUnreadableIn932))?;
        if let Some(reply) = searched(ctx, api, &name, &command, answer, given.clone())? {
            return Ok(Some(reply));
        }
    }
    Ok(None)
}

/// 子を起こす関数の借りる状態。
fn spawner<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Spawner<'a> {
    let process = ctx.process();
    let (_, core, env) = ctx.parts();
    Spawner { guest: Guest::new(env, process), code_page: core.code_page }
}

/// アプリケーションの名前 `name` を、探さず拡張子も足さず、現在のディレクトリから読んで起こす。
///
/// # 契約
/// - 拒む: `api` の測っていない道筋と、[`start_launch`] の拒むもの
/// - 後: 有れば [`start_launch`] の答え、無ければ `None` @test(sake::guests childproc::the_default_host_matches_windows) @test(sake::guests procw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
fn application_launch(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: &[u8], command: &[u16], answer: Answer, given: Given) -> Result<Option<Reply>, End> {
    let current = ctx.dll().current_dir.clone();
    let path = match resolve(name, name_page(ctx), &current) {
        Ok(path) => Some(path),
        Err(PathError::Guest(_)) => None,
        Err(PathError::Unsupported(case)) => return Err(unsupported(api, case)),
    };
    match path {
        Some(path) => start_launch(ctx, api, &path, Some(command), answer, given),
        None => Ok(None),
    }
}

/// 名前 `name` を探すディレクトリの順に見て、見つけた実行ファイルの読み込みを出す。どこにも無ければ `None`。
///
/// # 契約
/// - 拒む: `api` の測っていない道筋と、[`start_launch`] の拒むもの
/// - 後: 見つかれば [`start_launch`] の答え @test(sake::guests childproc::the_default_host_matches_windows) @test(sake::guests procw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
fn searched(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: &[u8], command: &[u16], answer: Answer, given: Given) -> Result<Option<Reply>, End> {
    for dir in search_dirs(ctx, name)? {
        let path = match resolve(name, name_page(ctx), &dir) {
            Ok(path) => path,
            Err(PathError::Guest(_)) => continue,
            Err(PathError::Unsupported(case)) => return Err(unsupported(api, case)),
        };
        if let Some(reply) = start_launch(ctx, api, &path, Some(command), answer, given.clone())? {
            return Ok(Some(reply));
        }
    }
    Ok(None)
}

/// `GetExitCodeProcess(プロセスのハンドル, 終了コードの出力先)`。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn get_exit_code_process(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, code_out): (Handle, Va)) -> Result<Reply, End> {
    const API: &str = "GetExitCodeProcess";
    if handle.0 == CURRENT_PROCESS {
        return Err(unsupported(API, Kernel32Case::OwnProcessExitCode));
    }
    let child = match ctx.core().handles.get(handle) {
        Some(Object::ChildProcess(child)) => child,
        Some(Object::Process(_)) => return Err(unsupported(API, Kernel32Case::OwnProcessExitCode)),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => return Err(unsupported(API, Kernel32Case::RegistryKeyHandle)),
        Some(
            Object::Null
            | Object::Pipe(_)
            | Object::ConsoleOutput(_)
            | Object::File(_)
            | Object::Event(_)
            | Object::Thread(_)
            | Object::Mutex(_)
            | Object::Change(_) | Object::Port(_) | Object::Shared(_)
            | Object::Semaphore(_)
            | Object::Timer(_)
            | Object::ChildThread(_)
            | Object::Token(..)
            | Object::Socket(_)
            | Object::Section(..)
            | Object::Snapshot(_) | Object::Directory(_),
        )
        | None => return ctx.fail(WinError::INVALID_HANDLE, FALSE),
    };
    let code = reported_exit_code(ctx.process_exit_code(child.process)?);
    crate::thread::write_exit_code(ctx, code_out.get(), code)
}

/// GetExitCodeProcess・GetExitCodeThread が書く終了コード: 終えていればその終了コード、動いていれば STILL_ACTIVE (0x103。
/// 終了コード 0x103 で終えたものと区別しない。guest/childproc.golden の running)。
///
/// # 契約
/// - 後: `Some(code)` なら `code`、`None` なら STILL_ACTIVE @kani(child_reported_exit_code)
pub(crate) fn reported_exit_code(code: Option<u32>) -> u32 {
    code.absent(Absent::Unset, STILL_ACTIVE)
}
