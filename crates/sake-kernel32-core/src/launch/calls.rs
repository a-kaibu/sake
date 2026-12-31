//! `CreateProcessA`・`CreateProcessW`・`WinExec` の処理。引数を読んで、起こす頼み ([`Spawn`]) にする。実行ファイルを探して
//! 読み込むのは頼みを運ぶ側で、見つからないときだけここへ戻る。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::{Bool32, Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::portable::{PortableArgs, ProcessInformationOut, SecurityIn, StartupInfoIn};
use sake_winapi::step::{Answer as Returned, Ask, Halt, Operation, Step, refuse_fault};
use sake_winapi::word::FALSE;

use super::{Answer, Extras, Handover, MAX_COMMAND, exe_names, handover_of, measured_arguments, startup_size, with_extension};
use crate::cases::Kernel32Case;
use crate::codepage::{CodePage, ansi, wide};

/// 子を起こす頼み。見つからなければ戻り、他はスレッドを止めて読み込みの後に子を起こして `answer` の形で答える。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spawn {
    /// アプリケーションの名前 (ANSI)。あれば探さず拡張子も足さず、現在のディレクトリから読む。
    pub application: Option<Vec<u8>>,
    /// コマンド行から作った、順に探す名前 (ANSI)。`None` は ANSI に直せない名前で、そこまで見つからなければ扱わない。
    pub names: Vec<Option<Vec<u8>>>,
    /// 子のコマンド行。
    pub command: Vec<u16>,
    /// 起こし終えたときの答え方。
    pub answer: Answer,
    /// 子に渡すハンドル。
    pub handover: Handover,
    /// 子の起動の情報の表示の指定 (`WinExec` の引数)。
    pub show: Option<u16>,
}

impl Ask for Spawn {
    type Reply = ();
}

/// 見つからなかったときの続き: 返す値。
#[derive(Clone, Copy, Debug, Save)]
pub struct Missing(u32);

/// 子を起こす関数の借りる状態。
pub struct Spawner<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// ANSI のコードページ。
    pub code_page: CodePage,
}

/// CreateProcess の引数。
pub type CreateArgs = (sake_mem::guest::Va, sake_mem::guest::Va, SecurityIn, SecurityIn, Bool32, Flags, sake_mem::guest::Va, sake_mem::guest::Va, StartupInfoIn, ProcessInformationOut);

/// 扱わない使い方の止め方。
fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// アプリケーションの名前とコマンド行。
type Names<T> = (Option<Vec<T>>, Vec<T>);

/// CreateProcess のアプリケーションの名前とコマンド行の引数を `read` で読む。コマンド行が NULL なら名前をコマンド行にする。
fn names_given<T: Clone>(
    spawner: &mut Spawner<'_>,
    (application, command): (sake_mem::guest::Va, sake_mem::guest::Va),
    read: impl Fn(&mut Guest<'_>, sake_mem::guest::Va) -> Result<Vec<T>, Halt>,
) -> Result<Names<T>, Halt> {
    let application = if application.get() == 0 { None } else { Some(read(&mut spawner.guest, application)?) };
    let line = match (command.get(), &application) {
        (0, None) => return Err(refused(Kernel32Case::NullName)),
        (0, Some(application)) => application.clone(),
        _ => read(&mut spawner.guest, command)?,
    };
    Ok((application, line))
}

/// ANSI の名前を読む。
fn ansi_text(guest: &mut Guest<'_>, at: sake_mem::guest::Va) -> Result<Vec<u8>, Halt> {
    refuse_fault(guest.c_string(at, MAX_COMMAND.saturating_add(1)), Kernel32Case::UnreadableCommandLine)?.ok_or(refused(Kernel32Case::CommandLineTooLong))
}

/// UTF-16 の名前を読む。
fn wide_text(guest: &mut Guest<'_>, at: sake_mem::guest::Va) -> Result<Vec<u16>, Halt> {
    refuse_fault(guest.wide_string(at, MAX_COMMAND.saturating_add(1)), Kernel32Case::UnreadableCommandLine)?.ok_or(refused(Kernel32Case::CommandLineTooLong))
}

/// STARTUPINFO と継承の求めから、子に渡すハンドル。
fn startup_handover(spawner: &mut Spawner<'_>, startup: StartupInfoIn, inherit: bool) -> Result<Handover, Halt> {
    let read = spawner.guest.read_vec(startup.at(), startup_size(startup.width()));
    let bytes = refuse_fault(read, Kernel32Case::UnreadableStartupInfo)?;
    handover_of(&bytes, startup.width(), inherit).ok_or(refused(Kernel32Case::UnmeasuredStartupInfo))
}

/// UTF-16 の名前 `units` を、ファイルの名前に使う ANSI のバイトにする。戻して `units` にならなければ `None`。
fn ansi_name(units: &[u16], code_page: CodePage) -> Option<Vec<u8>> {
    ansi(units, code_page).filter(|bytes| wide(bytes, code_page).is_some_and(|back| back == units))
}

/// 子を起こす関数一つ分の、引数の読み方。
pub trait Request {
    /// 引数の組。
    type Args: PortableArgs;

    /// 起こす頼みと、見つからないときに返す値。
    ///
    /// # Errors
    ///
    /// 扱わない引数。
    fn request(spawner: &mut Spawner<'_>, args: Self::Args) -> Result<(Spawn, u32), Halt>;
}

/// `R` の読み方で子を起こす関数。
pub struct Spawns<R>(core::marker::PhantomData<R>);

impl<R: Request> Operation for Spawns<R> {
    type Args = R::Args;
    type State<'a> = Spawner<'a>;
    type Ask = Spawn;
    type Next = Missing;

    fn start(mut spawner: Spawner<'_>, args: R::Args) -> Result<Step<Spawn, Missing>, Halt> {
        let (spawn, value) = R::request(&mut spawner, args)?;
        Ok(Step::Ask(spawn, Missing(value)))
    }

    fn resume(_: Spawner<'_>, Missing(value): Missing, (): ()) -> Result<Step<Spawn, Missing>, Halt> {
        Ok(Step::Done(Returned::fail(WinError::FILE_NOT_FOUND, value)))
    }
}

/// CreateProcess の引数から読んだもの。
struct Read<T> {
    application: Option<Vec<T>>,
    line: Vec<T>,
    handover: Handover,
    information: ProcessInformationOut,
}

/// CreateProcess の引数を、名前とコマンド行を `read` で読んで、確かめる順に読む。
fn create_args<T: Clone>(spawner: &mut Spawner<'_>, args: CreateArgs, read: impl Fn(&mut Guest<'_>, sake_mem::guest::Va) -> Result<Vec<T>, Halt>) -> Result<Read<T>, Halt> {
    let (application, command, process_security, thread_security, inherit, flags, environment, directory, startup, information) = args;
    let extras = Extras { process_security: process_security.at().get(), thread_security: thread_security.at().get(), flags: flags.0, environment: environment.get(), directory: directory.get() };
    if !measured_arguments(extras) {
        return Err(refused(Kernel32Case::UnmeasuredCreateProcess));
    }
    let (application, line) = names_given(spawner, (application, command), read)?;
    let handover = startup_handover(spawner, startup, inherit.0 != 0)?;
    Ok(Read { application, line, handover, information })
}

/// ANSI のコマンド行から作る、順に探す名前。
fn searched_names(line: &[u8]) -> Vec<Option<Vec<u8>>> {
    exe_names(line).into_iter().map(|(start, end)| Some(with_extension(line.get(start..end).absent_default(Absent::PastEnd)))).collect()
}

/// `CreateProcessA(アプリケーション, コマンド行, セキュリティ, セキュリティ, 継承, 旗, 環境, ディレクトリ, STARTUPINFO, PROCESS_INFORMATION)`。
///
/// # 契約
/// - 拒む: 測っていない引数 ([`measured_arguments`])、アプリケーションの名前も無い NULL のコマンド行、読めないコマンド行か
///   STARTUPINFO、[`handover_of`] の拒む STARTUPINFO、ANSI から UTF-16 に直せないコマンド行は扱わない
/// - 後: どの名前の候補もどのディレクトリにも無ければ FALSE と ERROR_FILE_NOT_FOUND。見つかれば読み込みの後に子を起こして答える
///   @test(sake::guests childproc::the_default_host_matches_windows)
pub struct CreateProcessA;

impl Request for CreateProcessA {
    type Args = CreateArgs;

    fn request(spawner: &mut Spawner<'_>, args: CreateArgs) -> Result<(Spawn, u32), Halt> {
        let Read { application, line, handover, information } = create_args(spawner, args, ansi_text)?;
        let command = wide(&line, spawner.code_page).ok_or(refused(Kernel32Case::NameUnreadableIn932))?;
        let names = if application.is_some() { Vec::new() } else { searched_names(&line) };
        Ok((Spawn { application, names, command, answer: Answer::Process(information), handover, show: None }, FALSE))
    }
}

/// `CreateProcessW`。引数は CreateProcessA と同じで、名前とコマンド行が UTF-16。
///
/// # 契約
/// - 拒む: CreateProcessA と同じものと、32767 単位を超えるコマンド行と、ANSI に直せない実行ファイルの名前は扱わない
/// - 後: CreateProcessA と同じで、子のコマンド行は渡した UTF-16 のまま (guest/procw.golden の beyond ansi) @test(sake::guests procw::the_default_host_matches_windows)
pub struct CreateProcessW;

impl Request for CreateProcessW {
    type Args = CreateArgs;

    fn request(spawner: &mut Spawner<'_>, args: CreateArgs) -> Result<(Spawn, u32), Halt> {
        let Read { application, line, handover, information } = create_args(spawner, args, wide_text)?;
        let code_page = spawner.code_page;
        let application = application.map(|name| ansi_name(&name, code_page).ok_or(refused(Kernel32Case::NameUnreadableIn932))).transpose()?;
        let names = if application.is_some() {
            Vec::new()
        } else {
            let name_in = |(start, end)| ansi_name(line.get(start..end).absent_default(Absent::PastEnd), code_page).map(|name| with_extension(&name));
            exe_names(&line).into_iter().map(name_in).collect()
        };
        Ok((Spawn { application, names, command: line, answer: Answer::WideProcess(information), handover, show: None }, FALSE))
    }
}

/// `WinExec(コマンド行, 表示の指定)`。
///
/// # 契約
/// - 拒む: NULL と読めないコマンド行は扱わない
/// - 後: 起こせれば 33 で最後のエラーは 0、子の STARTUPINFO は STARTF_USESHOWWINDOW と渡した表示の指定。実行ファイルがどこにも無ければ ERROR_FILE_NOT_FOUND を返して最後のエラーにする @test(sake::guests procw::the_default_host_matches_windows)
pub struct WinExec;

impl Request for WinExec {
    type Args = (sake_mem::guest::Va, Number);

    fn request(spawner: &mut Spawner<'_>, (command, show): Self::Args) -> Result<(Spawn, u32), Halt> {
        if command.get() == 0 {
            return Err(refused(Kernel32Case::NullName));
        }
        let line = ansi_text(&mut spawner.guest, command)?;
        let units = wide(&line, spawner.code_page).ok_or(refused(Kernel32Case::NameUnreadableIn932))?;
        // wShowWindow は 16 ビット。
        let [low, high, ..] = show.0.to_le_bytes();
        let show = Some(u16::from_le_bytes([low, high]));
        let spawn = Spawn { application: None, names: searched_names(&line), command: units, answer: Answer::Exec, handover: Handover::default(), show };
        Ok((spawn, WinError::FILE_NOT_FOUND.number()))
    }
}
