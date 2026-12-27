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

use sake_save::Save;
use sake_num::{OrAbsent as _, Absent};
use crate::win::args::{Bool32, Flags, Number};
use crate::win::kernel32::codepage::Length;
use kome::{IoId, ObjectId, ProcessId};

use crate::end::End;
use crate::guest::Va;
use crate::host::HostPath;
use crate::text::Wtf8;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, CURRENT_PROCESS, FALSE, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::{STILL_ACTIVE, WinError};
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::file::{Started, Unstarted, Writers, read_whole};
use crate::win::kernel32::names::{NamePage, name_page};
use crate::win::kernel32::path::{PathError, resolve};
use crate::win::{Pending, Reply, Whole, state};

/// 子のプロセスの関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "CreateProcessA", create_process_a),
    api!(Kernel32, "CreateProcessW", create_process_w),
    api!(Kernel32, "WinExec", win_exec),
    api!(Kernel32, "GetExitCodeProcess", portable get_exit_code_process),
];

/// 作った子のプロセスのハンドルが指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ChildProcess {
    /// kome のプロセス。
    #[save(1)]
    pub process: ProcessId,
    /// プロセスの終了で数が 1 になる資源 (親のプロセスが保持する)。
    #[save(2)]
    pub exit: ObjectId,
}

/// 作った子のプロセスの最初のスレッドのハンドルが指すもの。スレッド ID はプロセス ID から決まる ([`crate::win::main_thread_id`])
/// ので持たない (ハンドルの表の枠に収める)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ChildThread {
    /// スレッドの属する kome のプロセス。
    #[save(1)]
    pub process: ProcessId,
    /// スレッドの終了で数が 1 になる資源 (親のプロセスが保持する)。
    #[save(2)]
    pub exit: ObjectId,
}

/// 起こし方: 管理者に上げるかと、子に渡すハンドル。
#[derive(Clone, Copy, Debug)]
pub(in crate::win) struct Given {
    pub(in crate::win) elevated: bool,
    pub(in crate::win) handover: Handover,
}

/// 読み込み中の子の実行ファイル (要求の番号ごと、[`crate::win::Whole::Image`])。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(in crate::win) struct Launch {
    /// 子に見せる実行ファイルのパス (`C:\` から)。
    #[save(1)]
    pub(in crate::win) exe_path: String,
    /// 子のコマンド行 (既定の ANSI コードページから UTF-16 にしたもの)。
    #[save(2)]
    pub(in crate::win) command: Vec<u16>,
    /// 起こし終えたときの答え方。
    #[save(3)]
    pub(in crate::win) answer: Answer,
    /// 管理者に上げて起こすか (ShellExecuteExA の動詞 runas)。
    #[save(4)]
    pub(in crate::win) elevated: bool,
    /// 子に渡すハンドル。
    #[save(5, absent = Handover::default())]
    pub(in crate::win) handover: Handover,
}

/// 子に渡すハンドル: CreateProcessA の継承と、STARTUPINFO の標準ハンドル。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(in crate::win) struct Handover {
    /// 継承の印のあるハンドルを子に継ぐか。
    #[save(1)]
    pub(in crate::win) inherit: bool,
    /// STARTF_USESTDHANDLES の標準入力・出力・エラー。
    #[save(2)]
    pub(in crate::win) streams: Option<[u32; 3]>,
}

/// 子を起こし終えたときの、親への答え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::win) enum Answer {
    /// `CreateProcessA`: PROCESS_INFORMATION をこの番地へ書く。
    #[save(1)]
    Process(#[save(1)] Va),
    /// `ShellExecuteExA`: SHELLEXECUTEINFOA (この番地) の hInstApp と hProcess を書く。
    #[save(2)]
    Shell(#[save(1)] Va),
    /// `WinExec`: 33 を返す。値は渡された表示の指定 (子の wShowWindow)。
    #[save(3)]
    Exec(#[save(1)] u16),
    /// `CreateProcessW`: PROCESS_INFORMATION をこの番地へ書く。
    #[save(4)]
    WideProcess(#[save(1)] Va),
}

impl Answer {
    /// 起こすのを頼んだ関数の名前 (止めるときに使う)。
    pub(in crate::win) const fn api(self) -> &'static str {
        match self {
            Self::Process(_) => "CreateProcessA",
            Self::Shell(_) => "ShellExecuteExA",
            Self::Exec(_) => "WinExec",
            Self::WideProcess(_) => "CreateProcessW",
        }
    }
}

/// 見つけた実行ファイル `path` の読み込みを出す。読み終えたら子を起こして `answer` の形で答える
/// ([`crate::win::Windows::launch_settled`])。
///
/// # 契約
/// - 拒む: 空の実行ファイル、開けない・共有できない・4 GiB を超える実行ファイル、読み込みを出せない、対にならないサロゲートの
///   ある道筋、有るファイルなのにコマンド行が無い (`None`、ShellExecuteExA の引数の無い呼び出し) (どれも測っていない) なら `api` の
///   `Unsupported`。kome の失敗は `End`
/// - 後: 無いファイルか無いディレクトリなら `None` (何もしない)。他は読み込みを出して起動の内容を覚え、スレッドを止める答え
///   @test(sake::guests childproc::the_default_host_matches_windows) @test(sake::guests runas::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
///
/// 篩型で絞らない: コマンド行はどの長さでも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &HostPath, Option<&[u16]>, Answer, Given) -> Result<Option<Reply>, End>)]
pub(in crate::win) fn start_launch(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, path: &HostPath, command: Option<&[u16]>, answer: Answer, given: Given) -> Result<Option<Reply>, End> {
    let Given { elevated, handover } = given;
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
            ctx.dll_mut().launches.insert(io, Launch { exe_path, command: command.to_vec(), answer, elevated, handover });
            Ok(Some(Reply::Block(Pending::Whole { io, file, reader: Whole::Image, answer: None })))
        }
        Ok(Started::Empty) => Err(unsupported(api, Kernel32Case::EmptyExecutable)),
        Err(Unstarted::Unopenable | Unstarted::Shared | Unstarted::TooLarge | Unstarted::NoResources) => Err(unsupported(api, Kernel32Case::UnopenableExecutable)),
    }
}

/// STARTUPINFOA の大きさ (cb の値)。
const STARTUP_INFO_SIZE: u32 = 68;
/// STARTUPINFOA の dwFlags: 標準ハンドルを渡す。
const USE_STD_HANDLES: u32 = 0x100;

/// STARTUPINFOA の中身と継承の求め `inherit` から、子に渡すハンドル。cb が 68 で、他の欄が 0 か、旗が
/// STARTF_USESTDHANDLES で標準ハンドルだけがある。
///
/// # 契約
/// - 拒む: cb が 68 でないか、旗が STARTF_USESTDHANDLES の他、他の欄が 0 でない、旗の無い標準ハンドル、継承を偽にした旗は `None`
/// - 後: 旗があれば標準入力・出力・エラー、無ければ無し @test(sake::guests childpipe::the_default_host_matches_windows)
///
/// 篩型で絞らない: 中身はどの値でも (欄を読むだけ)
fn handover_of(fields: &[u8; 68], inherit: bool) -> Option<Handover> {
    let mut words = [0u32; 17];
    for (word, bytes) in words.iter_mut().zip(fields.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*bytes);
    }
    let [cb, p0, p1, p2, x, y, width, height, columns, rows, fill, flags, show, reserved, input, output, error] = words;
    if cb != STARTUP_INFO_SIZE || [p0, p1, p2, x, y, width, height, columns, rows, fill, show, reserved].iter().any(|&word| word != 0) {
        return None;
    }
    match flags {
        0 if input == 0 && output == 0 && error == 0 => Some(Handover { inherit, streams: None }),
        USE_STD_HANDLES if inherit => Some(Handover { inherit, streams: Some([input, output, error]) }),
        _ => None,
    }
}

/// コマンド行の長さの上限 (Windows の 32767 文字、0 を含まない)。
const MAX_COMMAND: usize = 32_767;
/// 足す拡張子。
const EXE: &[u8] = b".exe";

/// STARTF_USESHOWWINDOW (WinExec の子の起動の情報の旗)。
pub(in crate::win) const SHOW_GIVEN: u32 = 1;

/// WinExec が成功で返す値 (guest/procw.golden の exec)。
pub(in crate::win) const EXEC_STARTED: u32 = 33;

/// 測った引数の形か: セキュリティの属性も旗も環境もディレクトリも無い。
pub(in crate::win) const fn measured_arguments(process_security: u32, thread_security: u32, flags: u32, environment: u32, directory: u32) -> bool {
    process_security == 0 && thread_security == 0 && flags == 0 && environment == 0 && directory == 0
}

/// 空白かタブか。
fn blank<T: Copy + PartialEq + From<u8>>(unit: T) -> bool {
    unit == T::from(b' ') || unit == T::from(b'\t')
}

/// コマンド行 `command` から試す実行ファイルの名前の長さ (先頭からのバイト数) の並び。引用符で始まれば一つ (引用符の中)、
/// 他は空白かタブの前までを短い順に、最後に先頭の語の全体。
pub(in crate::win) fn exe_names<T: Copy + PartialEq + From<u8>>(command: &[T]) -> Vec<(usize, usize)> {
    if command.first() == Some(&T::from(b'"')) {
        return quoted_end(command).map(|end| vec![(1, end)]).absent_with(Absent::NotFound, Vec::new);
    }
    let mut names = Vec::new();
    for end in 1..=command.len() {
        if name_ends_at(command, end) {
            names.push((0, end));
        }
    }
    names
}

/// `"` で始まるコマンド行 `command` の引用符の中の名前の終わり (次の `"` の位置か、無ければ終わり)。中が空なら `None`。
///
/// # 契約
/// - 拒む: 引用符の中が空なら `None` @kani(child_quoted_end)
/// - 後: 1 より大きい終わりで、1 から終わりの前までに `"` が無く、終わりは `"` の位置かコマンド行の長さ @kani(child_quoted_end)
///
/// 篩型で絞らない: 切れ端はどの長さでも (位置を数えるだけ)
pub(in crate::win) fn quoted_end<T: Copy + PartialEq + From<u8>>(command: &[T]) -> Option<usize> {
    let end = command.iter().skip(1).position(|&unit| unit == T::from(b'"')).map(|at| at.saturating_add(1)).absent(Absent::NotFound, command.len());
    (end > 1).then_some(end)
}

/// 引用符で始まらないコマンド行 `command` で、先頭から `end` バイトが試す名前になるか (空白かタブの並びの直前か終わりで、
/// その前のバイトが空白でもタブでもない)。
///
/// # 契約
/// - 後: `0 < end <= len`、`end - 1` のバイトが空白でもタブでもなく、`end` が終わりか空白かタブの位置なら真 @kani(child_name_ends_at)
///
/// 篩型で絞らない: 位置はどの値でも (範囲の外は偽)
pub(in crate::win) fn name_ends_at<T: Copy + PartialEq + From<u8>>(command: &[T], end: usize) -> bool {
    let Some(&last) = command.get(end.wrapping_sub(1)) else {
        return false;
    };
    !blank(last) && command.get(end).is_none_or(|&next| blank(next))
}

/// 実行ファイルの名前 `name` の最後の部分に拡張子が無ければ `.exe` を足す。
pub(in crate::win) fn with_extension(name: &[u8]) -> Vec<u8> {
    let last = name.iter().rposition(|&byte| byte == b'\\' || byte == b'/').map(|at| at.saturating_add(1)).absent(Absent::NotFound, 0);
    let mut out = name.to_vec();
    if !name.get(last..).absent_default(Absent::PastEnd).contains(&b'.') {
        out.extend_from_slice(EXE);
    }
    out
}

/// 名前 `name` を探すディレクトリ (区切りかドライブのある名前は現在のディレクトリだけ)。
fn search_dirs(ctx: &Ctx<'_, '_, Kernel32>, name: &[u8]) -> Result<Vec<HostPath>, End> {
    if name.iter().any(|&byte| byte == b'\\' || byte == b'/' || byte == b':') {
        return Ok(vec![ctx.dll().current_dir.clone()]);
    }
    standard_dirs(ctx, "CreateProcessA")
}

/// 関数 `api` が、所を書いていない名前を探すディレクトリ (実行ファイルと、`SearchPathA` の既定の並び)。
///
/// # 契約
/// - 拒む: 実行ファイルか `PATH` のディレクトリの名前を読めなければ `api` の `Unsupported`
/// - 後: 親の実行ファイルのディレクトリ・現在のディレクトリ・`C:\Windows\SYSTEM32`・`C:\Windows\System`・`C:\Windows`・
///   `PATH` の空でない各ディレクトリ @test(sake::guests mmioname::the_default_host_matches_windows)
pub(super) fn standard_dirs(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str) -> Result<Vec<HostPath>, End> {
    let current = ctx.dll().current_dir.clone();
    let page = NamePage::ansi(ctx.core().code_page);
    let root = HostPath::new(Vec::new());
    let refused = |error: PathError| match error {
        PathError::Guest(_) => unsupported(api, Kernel32Case::UnreadableSearchDirectory),
        PathError::Unsupported(case) => unsupported(api, case),
    };
    let exe = resolve(&ctx.dll().process_text.exe_ansi, page, &root).map_err(refused)?;
    let exe_dir = HostPath::new(exe.parts().split_last().map(|(_, parents)| parents.to_vec()).absent_with(Absent::Empty, Vec::new));
    let windows = |parts: &[&str]| HostPath::new(parts.iter().map(|&part| Wtf8::from(part)).collect());
    let mut dirs = vec![exe_dir, current, windows(&["Windows", "SYSTEM32"]), windows(&["Windows", "System"]), windows(&["Windows"])];
    if let Some(path) = ctx.dll().environment.value(b"PATH", ctx.core().code_page)? {
        for dir in path.split(|&byte| byte == b';') {
            if dir.is_empty() {
                continue;
            }
            let mut text = dir.to_vec();
            if !text.ends_with(b"\\") {
                text.push(b'\\');
            }
            dirs.push(resolve(&text, page, &root).map_err(refused)?);
        }
    }
    Ok(dirs)
}

/// `CreateProcessA(アプリケーション, コマンド行, セキュリティ, セキュリティ, 継承, 旗, 環境, ディレクトリ, STARTUPINFO, PROCESS_INFORMATION)`。
///
/// # 契約
/// - 拒む: 測っていない引数 ([`measured_arguments`])、アプリケーションの名前も無い NULL のコマンド行、読めないコマンド行か
///   STARTUPINFO、[`handover_of`] の拒む STARTUPINFO、継げないハンドル、空の実行ファイル、開けない・共有できない・4 GiB を超える実行ファイル、読み込みを出せない (どれも測っていない)
///   なら `Unsupported`。kome の失敗は `End`
/// - 後: どの名前の候補もどのディレクトリにも無ければ FALSE と ERROR_FILE_NOT_FOUND (PROCESS_INFORMATION は書かない、guest/childproc.golden の
///   missing)。見つかれば実行ファイル全体の読み込みを出してスレッドを止め、読み終えたら子を起こして答える
///   ([`crate::win::Windows::launch_settled`]) @test(sake::guests childproc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va, Va, Bool32, Flags, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn create_process_a(
    ctx: &mut Ctx<'_, '_, Kernel32>,
    (application, command, process_security, thread_security, inherit, flags, environment, directory, startup, information): (Va, Va, Va, Va, Bool32, Flags, Va, Va, Va, Va),
) -> Result<Reply, End> {
    const API: &str = "CreateProcessA";
    if !measured_arguments(process_security.get(), thread_security.get(), flags.0, environment.get(), directory.get()) {
        return Err(unsupported(API, Kernel32Case::UnmeasuredCreateProcess));
    }
    let read = |ctx: &mut Ctx<'_, '_, Kernel32>, at: Va| {
        let too_long = unsupported(API, Kernel32Case::CommandLineTooLong);
        abi::read_name(ctx.process(), ctx.env(), at, MAX_COMMAND, too_long).or_unsupported(API, Kernel32Case::UnreadableCommandLine)
    };
    let (application, line) = names_given(ctx, API, (application, command), read)?;
    let handover = startup_handover(ctx, API, startup, inherit.0 != 0)?;
    let code_page = ctx.core().code_page;
    let units = super::codepage::wide(&line, code_page).ok_or(unsupported(API, Kernel32Case::NameUnreadableIn932))?;
    // アプリケーションの名前は、探さず拡張子も足さず、現在のディレクトリから読む。
    if let Some(name) = application {
        return application_launch(ctx, API, &name, &units, Answer::Process(information), Given { elevated: false, handover });
    }
    let names = exe_names(&line).into_iter().map(|(start, end)| with_extension(line.get(start..end).absent_default(Absent::PastEnd)));
    for name in names {
        if let Some(reply) = searched(ctx, API, &name, &units, Answer::Process(information), Given { elevated: false, handover })? {
            return Ok(reply);
        }
    }
    ctx.fail(WinError::FILE_NOT_FOUND, FALSE)
}

/// アプリケーションの名前とコマンド行。
type Names<T> = (Option<Vec<T>>, Vec<T>);

/// CreateProcess のアプリケーションの名前とコマンド行の引数 `at` を `read` で読む。コマンド行が NULL なら名前をコマンド行にする。
///
/// # 契約
/// - 拒む: 両方 NULL なら `api` の `Unsupported`。`read` の拒むもの
/// - 後: 名前 (NULL なら無し) とコマンド行 @test(sake::guests childproc::the_default_host_matches_windows) @test(sake::guests procw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
fn names_given<T: Clone>(
    ctx: &mut Ctx<'_, '_, Kernel32>,
    api: &'static str,
    (application, command): (Va, Va),
    read: impl Fn(&mut Ctx<'_, '_, Kernel32>, Va) -> Result<Vec<T>, End>,
) -> Result<Names<T>, End> {
    let application = if application.get() == 0 { None } else { Some(read(ctx, application)?) };
    let line = match (command.get(), &application) {
        (0, None) => return Err(unsupported(api, Kernel32Case::NullName)),
        (0, Some(application)) => application.clone(),
        _ => read(ctx, command)?,
    };
    Ok((application, line))
}

/// STARTUPINFO (`startup`) と継承の求めから、子に渡すハンドル。
///
/// # 契約
/// - 拒む: 読めない STARTUPINFO と [`handover_of`] の拒むものは `api` の `Unsupported`
/// - 後: [`handover_of`] の答え @test(sake::guests childpipe::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
fn startup_handover(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, startup: Va, inherit: bool) -> Result<Handover, End> {
    let mut fields = [0u8; 68];
    abi::read_into(ctx.process(), ctx.env(), startup, &mut fields).or_unsupported(api, Kernel32Case::UnreadableStartupInfo)?;
    handover_of(&fields, inherit).ok_or(unsupported(api, Kernel32Case::UnmeasuredStartupInfo))
}

/// アプリケーションの名前 `name` を、探さず拡張子も足さず、現在のディレクトリから読んで起こす。
///
/// # 契約
/// - 拒む: `api` の測っていない道筋と、[`start_launch`] の拒むもの
/// - 後: 有れば [`start_launch`] の答え、無ければ ERROR_FILE_NOT_FOUND で FALSE @test(sake::guests childproc::the_default_host_matches_windows) @test(sake::guests procw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
///
/// 篩型で絞らない: コマンド行はどの長さでも (覚えるだけ)
fn application_launch(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: &[u8], command: &[u16], answer: Answer, given: Given) -> Result<Reply, End> {
    let current = ctx.dll().current_dir.clone();
    let path = match resolve(name, name_page(ctx), &current) {
        Ok(path) => Some(path),
        Err(PathError::Guest(_)) => None,
        Err(PathError::Unsupported(case)) => return Err(unsupported(api, case)),
    };
    if let Some(path) = path
        && let Some(reply) = start_launch(ctx, api, &path, Some(command), answer, given)?
    {
        return Ok(reply);
    }
    ctx.fail(WinError::FILE_NOT_FOUND, FALSE)
}

/// 名前 `name` を探すディレクトリの順に見て、見つけた実行ファイルの読み込みを出す。どこにも無ければ `None`。
///
/// # 契約
/// - 拒む: `api` の測っていない道筋と、[`start_launch`] の拒むもの
/// - 後: 見つかれば [`start_launch`] の答え @test(sake::guests childproc::the_default_host_matches_windows) @test(sake::guests procw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
///
/// 篩型で絞らない: コマンド行はどの長さでも (覚えるだけ)
fn searched(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: &[u8], command: &[u16], answer: Answer, given: Given) -> Result<Option<Reply>, End> {
    for dir in search_dirs(ctx, name)? {
        let path = match resolve(name, name_page(ctx), &dir) {
            Ok(path) => path,
            Err(PathError::Guest(_)) => continue,
            Err(PathError::Unsupported(case)) => return Err(unsupported(api, case)),
        };
        if let Some(reply) = start_launch(ctx, api, &path, Some(command), answer, given)? {
            return Ok(Some(reply));
        }
    }
    Ok(None)
}

/// UTF-16 の名前 `units` を、ファイルの名前に使う ANSI のバイトにする。
///
/// # 契約
/// - 拒む: ANSI に直すと元に戻らない名前は `api` の `Unsupported`
/// - 後: 戻せば `units` になるバイト @test(sake::guests procw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (変換するだけ)
fn ansi_name(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, units: &[u16]) -> Result<Vec<u8>, End> {
    let code_page = ctx.core().code_page;
    let bytes = super::codepage::ansi(units, code_page).filter(|bytes| super::codepage::wide(bytes, code_page).is_some_and(|back| back == units));
    bytes.ok_or(unsupported(api, Kernel32Case::NameUnreadableIn932))
}

/// `CreateProcessW`。引数は CreateProcessA と同じで、名前とコマンド行が UTF-16。
///
/// # 契約
/// - 拒む: CreateProcessA と同じものと、32767 単位を超えるコマンド行と、ANSI に直せない実行ファイルの名前は `Unsupported`
/// - 後: CreateProcessA と同じで、子のコマンド行は渡した UTF-16 のまま (guest/procw.golden の beyond ansi) @test(sake::guests procw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va, Va, Bool32, Flags, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn create_process_w(
    ctx: &mut Ctx<'_, '_, Kernel32>,
    (application, command, process_security, thread_security, inherit, flags, environment, directory, startup, information): (Va, Va, Va, Va, Bool32, Flags, Va, Va, Va, Va),
) -> Result<Reply, End> {
    const API: &str = "CreateProcessW";
    if !measured_arguments(process_security.get(), thread_security.get(), flags.0, environment.get(), directory.get()) {
        return Err(unsupported(API, Kernel32Case::UnmeasuredCreateProcess));
    }
    let read = |ctx: &mut Ctx<'_, '_, Kernel32>, at: Va| {
        let units = super::codepage::read_units(ctx.process(), ctx.env(), at.get(), Length::Terminated)?.ok_or(unsupported(API, Kernel32Case::UnreadableCommandLine))?;
        let units = units.strip_suffix(&[0]).ok_or(state("終わりの 0 の無いコマンド行"))?.to_vec();
        if units.len() > MAX_COMMAND {
            return Err(unsupported(API, Kernel32Case::CommandLineTooLong));
        }
        Ok::<_, End>(units)
    };
    let (application, line) = names_given(ctx, API, (application, command), read)?;
    let handover = startup_handover(ctx, API, startup, inherit.0 != 0)?;
    let answer = Answer::WideProcess(information);
    let given = Given { elevated: false, handover };
    if let Some(name) = application {
        let name = ansi_name(ctx, API, &name)?;
        return application_launch(ctx, API, &name, &line, answer, given);
    }
    for (start, end) in exe_names(&line) {
        let name = with_extension(&ansi_name(ctx, API, line.get(start..end).absent_default(Absent::PastEnd))?);
        if let Some(reply) = searched(ctx, API, &name, &line, answer, given)? {
            return Ok(reply);
        }
    }
    ctx.fail(WinError::FILE_NOT_FOUND, FALSE)
}

/// `WinExec(コマンド行, 表示の指定)`。
///
/// # 契約
/// - 拒む: NULL と読めないコマンド行は `Unsupported`。[`start_launch`] の拒むもの
/// - 後: 起こせれば 33 で最後のエラーは 0、子の STARTUPINFO は STARTF_USESHOWWINDOW と渡した表示の指定。実行ファイルがどこにも無ければ ERROR_FILE_NOT_FOUND を返して最後のエラーにする @test(sake::guests procw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Number)) -> Result<Reply, End>)]
fn win_exec(ctx: &mut Ctx<'_, '_, Kernel32>, (command, show): (Va, Number)) -> Result<Reply, End> {
    const API: &str = "WinExec";
    if command.get() == 0 {
        return Err(unsupported(API, Kernel32Case::NullName));
    }
    let too_long = unsupported(API, Kernel32Case::CommandLineTooLong);
    let line = abi::read_name(ctx.process(), ctx.env(), command, MAX_COMMAND, too_long).or_unsupported(API, Kernel32Case::UnreadableCommandLine)?;
    let units = super::codepage::wide(&line, ctx.core().code_page).ok_or(unsupported(API, Kernel32Case::NameUnreadableIn932))?;
    // wShowWindow は 16 ビット。
    let show = crate::guest::low_half(show.0);
    let given = Given { elevated: false, handover: Handover::default() };
    for (start, end) in exe_names(&line) {
        let name = with_extension(line.get(start..end).absent_default(Absent::PastEnd));
        if let Some(reply) = searched(ctx, API, &name, &units, Answer::Exec(show), given)? {
            return Ok(reply);
        }
    }
    let code = WinError::FILE_NOT_FOUND;
    ctx.fail(code, code.number())
}

/// ShellExecuteExA の起動: ドライブから書いた実行ファイル `file` を、コマンド行 `command` (既定の ANSI コードページ。引数の無い呼び出しは `None`) で起こす読み込みを出す。
///
/// # 契約
/// - 拒む: 道筋にできない名前、既定の ANSI コードページで読めないコマンド行は `ShellExecuteExA` の `Unsupported`。[`start_launch`] の拒むもの
/// - 後: 無ければ `None` (何もしない)。有れば [`start_launch`] の答え (起こし終えたら SHELLEXECUTEINFOA `info` に答える。`elevated` は
///   管理者に上げるか) @test(sake::guests runas::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (道筋にして渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &[u8], Option<&[u8]>, Va, bool) -> Result<Option<Reply>, End>)]
pub fn shell_launch(ctx: &mut Ctx<'_, '_, Kernel32>, file: &[u8], command: Option<&[u8]>, info: Va, elevated: bool) -> Result<Option<Reply>, End> {
    const API: &str = "ShellExecuteExA";
    let code_page = ctx.core().code_page;
    let current = ctx.dll().current_dir.clone();
    let path = match resolve(file, NamePage::ansi(code_page), &current) {
        Ok(path) => path,
        Err(PathError::Guest(_)) => return Err(unsupported(API, Kernel32Case::UnmeasuredExecuteFile)),
        Err(PathError::Unsupported(case)) => return Err(unsupported(API, case)),
    };
    let units = match command {
        Some(command) => Some(super::codepage::wide(command, code_page).ok_or(unsupported(API, Kernel32Case::NameUnreadableIn932))?),
        None => None,
    };
    start_launch(ctx, API, &path, units.as_deref(), Answer::Shell(info), Given { elevated, handover: Handover::default() })
}

/// 子のプロセスの PROCESS_INFORMATION を書く。
///
/// # 契約
/// - 拒む: 書けなければ (呼び出しのときは読めた) `CreateProcessA` の `Unsupported`。kome の失敗は `End`
/// - 後: プロセスのハンドル・スレッドのハンドル・プロセス ID・スレッド ID を `information` へ書く (guest/childproc.golden の create.*) @test(sake::guests childproc::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリへ書くだけ)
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
            | Object::Change(_) | Object::Port(_)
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
    super::thread::write_exit_code(ctx, code_out.get(), code)
}

/// GetExitCodeProcess・GetExitCodeThread が書く終了コード: 終えていればその終了コード、動いていれば STILL_ACTIVE (0x103。
/// 終了コード 0x103 で終えたものと区別しない。guest/childproc.golden の running)。
///
/// # 契約
/// - 後: `Some(code)` なら `code`、`None` なら STILL_ACTIVE @kani(child_reported_exit_code)
///
/// 篩型で絞らない: 終了コードはどの値でも (そのまま返す)
pub(in crate::win) fn reported_exit_code(code: Option<u32>) -> u32 {
    code.absent(Absent::Unset, STILL_ACTIVE)
}
