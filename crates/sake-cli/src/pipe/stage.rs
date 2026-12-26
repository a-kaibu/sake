//! パイプの段: 一つのコマンドを、止まるまで少しずつ進める。

use std::cell::RefCell;
use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;

use sake::end::End;
use sake::host::{Clock, StorageError, Written};
use sake::run::{Arguments, FontList, Pause, PopupMenus, Reference, Slice, Stdin, Wait};
use sake::session::{Advanced, Fed, Feed, Flow, Started};
use sake_guestmem::region::VecRegion;
use sake_host_native::{NativeHost, Pipe, read_program};
use sake_linux::disk::{Executable, home};
use sake_linux::elf::machine;
use sake_linux::machine::{Arm64, I386, Machine};
use sake_linux::stack::{Contents, Identity};
use sake_mac::input::{Arrival, Input, Span};
use sake_linux::Spaces;
use sake_files::store::InMemory;

use super::CAPACITY;
use super::channel::Reading;
use super::gui::{self, Gui, Output};
use crate::input::StandardInput;
use crate::{NOT_EXITED, USAGE, read};

/// Windows の段を一度に進める命令の数。
const SLICE: u64 = 100_000;

/// Linux と Mac の段が分け合う、一つのカーネルのアドレス空間 (どちらの段も無ければ作らない)。
#[derive(Default)]
pub(super) struct Shared {
    spaces: Option<Spaces<VecRegion>>,
}

impl Shared {
    /// 分け合うアドレス空間。`os` の段を読み込んだ後は、ある。
    fn spaces(&mut self, os: &str) -> Result<&mut Spaces<VecRegion>, ExitCode> {
        let Some(spaces) = &mut self.spaces else { return Err(failed(os, &"カーネルが無い")) };
        Ok(spaces)
    }
}

/// 段ごとの実行器。
pub(super) type Executors = Vec<Reference>;

/// 段の入力: 一つ目の段は外の標準入力、他は前の段のパイプ。
pub(super) enum Source<'a> {
    /// このコマンドの標準入力。
    Outer(&'a mut StandardInput),
    /// 前の段の出力。
    Pipe(Reading<'a>),
}

/// 待たずに取り出した入力。
pub(super) enum Taken {
    Bytes(Vec<u8>),
    Nothing,
    Ended,
}

impl Source<'_> {
    /// 届いている分を、待たずに取り出す。
    pub(super) fn take(&mut self) -> Result<Taken, StorageError> {
        match self {
            Source::Outer(input) => match input.wait(Some(Span::from_nanos(0)))? {
                Arrival::Nothing => Ok(Taken::Nothing),
                Arrival::Ended => Ok(Taken::Ended),
                Arrival::Bytes => {
                    let bytes = input.arrived()?.to_vec();
                    input.consume(bytes.len());
                    Ok(Taken::Bytes(bytes))
                }
            },
            Source::Pipe(Reading(pipe)) => {
                let bytes = pipe.pending().to_vec();
                pipe.consume(bytes.len());
                Ok(match (bytes.is_empty(), pipe.is_closed()) {
                    (false, _) => Taken::Bytes(bytes),
                    (true, true) => Taken::Ended,
                    (true, false) => Taken::Nothing,
                })
            }
        }
    }

    /// 読む者が居なくなった。
    fn abandon(&mut self) {
        if let Source::Pipe(Reading(pipe)) = self {
            pipe.abandon();
        }
    }
}

impl Input for Source<'_> {
    fn arrived(&mut self) -> Result<&[u8], StorageError> {
        match self {
            Source::Outer(input) => input.arrived(),
            Source::Pipe(channel) => channel.arrived(),
        }
    }

    fn wait(&mut self, limit: Option<Span>) -> Result<Arrival, StorageError> {
        match self {
            Source::Outer(input) => input.wait(limit),
            Source::Pipe(channel) => channel.wait(limit),
        }
    }

    fn closed(&mut self) -> Result<bool, StorageError> {
        match self {
            Source::Outer(input) => input.closed(),
            Source::Pipe(channel) => channel.closed(),
        }
    }

    fn consume(&mut self, count: usize) {
        match self {
            Source::Outer(input) => input.consume(count),
            Source::Pipe(channel) => channel.consume(count),
        }
    }

    fn random(&mut self, out: &mut [u8]) -> Result<(), StorageError> {
        crate::input::random(out)
    }
}

/// 段を一度進めた結果。
pub(super) enum Step {
    /// まだ進められる。
    Ran,
    /// 入力が届くまで進めない。
    Starved,
    /// この時間が過ぎるまで進めない。
    Sleeping(Span),
    /// 終わった。値はシェルと同じ終了コード。
    Over(u8),
}

/// パイプの一つの段。
pub(super) enum Stage<'r> {
    Linux(Box<Linux<I386<'r, Reference>>>),
    LinuxArm64(Box<Linux<Arm64<'r, Reference>>>),
    Mac(Box<Mac<'r>>),
    Windows(Windows),
    GuiLinux(Box<Gui<crate::agent::linux::Running<'static, NativeHost, InMemory>>>),
    GuiMac(Box<Gui<crate::agent::mac::Running<NativeHost>>>),
    GuiWindows(Box<Gui<crate::agent::windows::Running>>),
}

impl Stage<'_> {
    /// 次に止まる所まで進める。
    pub(super) fn step(&mut self, shared: &mut Shared, input: &mut Source<'_>) -> Result<Step, ExitCode> {
        match self {
            Stage::Linux(stage) => stage.step(shared, input),
            Stage::LinuxArm64(stage) => stage.step(shared, input),
            Stage::Mac(stage) => stage.step(shared, input),
            Stage::Windows(stage) => stage.step(input),
            Stage::GuiLinux(stage) => stage.step(input),
            Stage::GuiMac(stage) => stage.step(input),
            Stage::GuiWindows(stage) => stage.step(input),
        }
    }
}

/// 全ての段が進めないときに、`sleeping` の時間か、`outer` が真なら外の標準入力が届くまで待つ。
pub(super) fn wait(input: &mut StandardInput, sleeping: Option<Span>, outer: bool) -> Result<(), String> {
    match (sleeping, outer) {
        (None, false) => Err("パイプのどの段も進めない".to_owned()),
        (Some(time), false) => {
            crate::input::sleep(time);
            Ok(())
        }
        (limit, true) => input.wait(limit).map(|_| ()).map_err(|error| format!("標準入力: {error:?}")),
    }
}

fn failed(what: &str, why: &dyn std::fmt::Debug) -> ExitCode {
    eprintln!("sake: {what}: {why:?}");
    ExitCode::from(NOT_EXITED)
}

/// `command` (実行ファイルと引数) の段を作る。実行ファイルの形で、Linux (ELF)・Mac (Mach-O)・Windows (他) を選ぶ。
/// 標準出力は、`output` があればそのパイプへ、無ければこのコマンドの標準出力へ書く。
pub(super) fn load<'r>(shared: &mut Shared, command: &[String], output: Option<Rc<RefCell<Pipe>>>, executor: &'r mut Reference) -> Result<Stage<'r>, ExitCode> {
    let Some((path, arguments)) = command.split_first() else { return Err(ExitCode::from(USAGE)) };
    if path == "gui" {
        return gui(arguments, output);
    }
    let exe = read(Path::new(path))?;
    let host = |root: PathBuf| match &output {
        Some(pipe) => NativeHost::new(root).with_output_to(pipe.clone()),
        None => NativeHost::new(root),
    };
    if let Some(abi) = machine(&exe) {
        let host = host(PathBuf::new());
        return match abi {
            sake_linux::abi::Abi::Arm64 => linux(shared, Arm64::new(executor), host, command, &exe).map(Box::new).map(Stage::LinuxArm64),
            sake_linux::abi::Abi::I386 => linux(shared, I386::new(executor), host, command, &exe).map(Box::new).map(Stage::Linux),
        };
    }
    // Mach-O の 64 ビット (リトルエンディアン) と、複数の CPU をまとめた形。
    if exe.starts_with(&[0xCF, 0xFA, 0xED, 0xFE]) || exe.starts_with(&[0xCA, 0xFE, 0xBA, 0xBE]) {
        return mac(shared, executor, host(PathBuf::new()), command, &exe).map(Box::new).map(Stage::Mac);
    }
    let path = Path::new(path);
    let root = path.parent().map_or_default(PathBuf::from);
    windows(host(root), path, arguments).map(Stage::Windows)
}

/// `gui` の後ろの引数の段。アプリは自分のカーネルで動き、他の段とはパイプのバイトだけでつなぐ。アプリの標準出力は
/// 標準エラーへ出る。
fn gui<'r>(words: &[String], output: Option<Rc<RefCell<Pipe>>>) -> Result<Stage<'r>, ExitCode> {
    let usage = |message: String| {
        eprintln!("sake: {message}");
        ExitCode::from(USAGE)
    };
    let (fonts, words) = match words.split_first_chunk::<2>() {
        Some(([flag, dir], rest)) if flag == "--fonts" => (Some(PathBuf::from(dir)), rest),
        Some(_) | None => (None, words),
    };
    let script = gui::script(words).map_err(usage)?;
    let Some((path, arguments)) = script.command.split_first() else { return Err(ExitCode::from(USAGE)) };
    let path = PathBuf::from(path);
    let output = output.map_or(Output::Stdout, Output::Pipe);
    let screen_host = |root: PathBuf| NativeHost::new(root).with_virtual_clock().with_output_on_stderr();
    let no_fonts = || if fonts.is_some() { Err(usage("--fonts は Windows の実行ファイルだけで使う".to_owned())) } else { Ok(()) };
    if crate::agent::linux::is_elf(&path) {
        no_fonts()?;
        let contents = read(&path)?;
        // ホストとファイルの木は、段が終わるまで (このコマンドの終わりまで) 使う。
        let host = Box::leak(Box::new(screen_host(PathBuf::new())));
        let words = crate::agent::linux::command_line(&path, arguments).map_err(usage)?;
        let disk = Box::leak(Box::new(crate::agent::linux::disk(host.wall(), &words, &contents, &[]).map_err(usage)?));
        let started = crate::agent::linux::start(host, disk, &words, sake_linux::run::Options::default()).map_err(usage)?;
        return Ok(Stage::GuiLinux(Box::new(Gui::new(started, script, output))));
    }
    if crate::agent::mac::is_macho(&path) {
        no_fonts()?;
        let contents = read(&path)?;
        let words: Vec<&[u8]> = script.command.iter().map(String::as_bytes).collect();
        let Some(name) = words.first().copied() else { return Err(ExitCode::from(USAGE)) };
        let files = sake_mac::home::files().map_err(|why| failed("標準の記述子", &why))?;
        let program = sake_mac::run::Program { exe: &contents, contents: sake_mac::stack::Contents { path: name, arguments: &words, environment: &[] } };
        let started = crate::agent::mac::start(screen_host(PathBuf::new()), files, program, sake_mac::run::Options::default());
        return Ok(Stage::GuiMac(Box::new(Gui::new(started, script, output))));
    }
    let exe = crate::Exe { path: path.clone(), fonts, font_list: FontList::Supplied, stdin: None, arguments: arguments.to_vec() };
    let root = path.parent().map_or_default(PathBuf::from);
    crate::with_program(&exe, |program| {
        // 画面の木で操作するので、絵の描けないポップアップメニューも開く。
        let options = sake::run::Options { popup_menus: PopupMenus::Undrawn, ..sake::run::Options::default() };
        Ok(Stage::GuiWindows(Box::new(Gui::new(crate::agent::windows::start(screen_host(root), program, options), script, output))))
    })
}

/// Linux の段。
pub(super) struct Linux<M: Machine> {
    processes: sake_linux::run::Processes<M>,
    disk: sake_linux::disk::Disk<sake_files::store::InMemory>,
    host: NativeHost,
    options: sake_linux::run::Options,
}

fn linux<M: Machine<Region = VecRegion>>(shared: &mut Shared, mut machine: M, mut host: NativeHost, command: &[String], exe: &[u8]) -> Result<Linux<M>, ExitCode> {
    let owned: Vec<CString> = command.iter().map(|word| CString::new(word.as_str())).collect::<Result<_, _>>().map_err(|error| failed("引数", &error))?;
    let arguments: Vec<_> = owned.iter().map(CString::as_c_str).collect();
    let Some(name) = arguments.first().copied() else { return Err(ExitCode::from(USAGE)) };
    let identity = Identity { user: 1000, group: 1000, process: std::process::id(), parent: 1, process_group: 1, session: 1 };
    let contents = Contents { path: name, arguments: &arguments, environment: &[], identity };
    let options = sake_linux::run::Options { yields: true, ..Default::default() };
    let mut disk = home(identity, host.wall(), Executable { name, contents: exe }).map_err(|why| failed("ファイルの木", &why))?;
    if shared.spaces.is_none() {
        let region = machine.begin();
        shared.spaces = Some(sake_linux::run::spaces(&mut host, region, options.limits).map_err(|why| failed("カーネル", &why))?);
    }
    let spaces = shared.spaces("Linux")?;
    // 読み込みでは入力を読まないので、空のパイプを渡す。
    let mut none = Pipe::default();
    let processes = sake_linux::run::Processes::load(spaces, &mut host, &mut Reading(&mut none), &mut disk, machine, contents, options).map_err(|why| failed("Linux", &why))?;
    Ok(Linux { processes, disk, host, options })
}

impl<M: Machine<Region = VecRegion>> Linux<M> {
    fn step(&mut self, shared: &mut Shared, input: &mut Source<'_>) -> Result<Step, ExitCode> {
        let spaces = shared.spaces("Linux")?;
        match self.processes.advance(spaces, &mut self.host, input, &mut self.disk, self.options) {
            Ok(sake_linux::run::Progress::Ran) => Ok(Step::Ran),
            Ok(sake_linux::run::Progress::Waiting) => Ok(Step::Starved),
            Ok(sake_linux::run::Progress::Over(end)) | Err(end) => {
                use sake_linux::end::End;
                Ok(Step::Over(match &end {
                    End::Exited(code) => *code,
                    End::Signaled(signal) => signal.number().saturating_add(128),
                    end @ (End::Unsupported(_) | End::BadImage(_) | End::ArgumentsTooLong | End::Aborted(_) | End::Host(_)) => {
                        eprintln!("sake: Linux: {end:?}");
                        NOT_EXITED
                    }
                }))
            }
        }
    }
}

/// Mac の段。
pub(super) struct Mac<'r> {
    process: sake_mac::run::Process,
    files: sake_files::Files<sake_files::store::InMemory>,
    host: NativeHost,
    executor: &'r mut Reference,
    options: sake_mac::run::Options,
}

fn mac<'r>(shared: &mut Shared, executor: &'r mut Reference, mut host: NativeHost, command: &[String], exe: &[u8]) -> Result<Mac<'r>, ExitCode> {
    let options = sake_mac::run::Options::default();
    let words: Vec<&[u8]> = command.iter().map(String::as_bytes).collect();
    let Some(path) = words.first().copied() else { return Err(ExitCode::from(USAGE)) };
    let contents = sake_mac::stack::Contents { path, arguments: &words, environment: &[] };
    let mut files = sake_mac::home::files().map_err(|why| failed("標準の記述子", &why))?;
    if shared.spaces.is_none() {
        let region = sake::run::Executor::begin(executor);
        shared.spaces = Some(sake_mac::run::spaces(&mut host, region, options.limits).map_err(|why| failed("カーネル", &why))?);
    }
    let spaces = shared.spaces("Mac")?;
    let process = sake_mac::run::Process::load(spaces, &mut files, exe, contents, options).map_err(|why| failed("Mac", &why))?;
    Ok(Mac { process, files, host, executor, options })
}

impl Mac<'_> {
    fn step(&mut self, shared: &mut Shared, input: &mut Source<'_>) -> Result<Step, ExitCode> {
        let spaces = shared.spaces("Mac")?;
        match self.process.step(spaces, &mut self.host, input, self.executor, &mut self.files, self.options) {
            Ok(sake_mac::run::Progress::Ran) => Ok(Step::Ran),
            Ok(sake_mac::run::Progress::Waiting) => Ok(Step::Starved),
            Ok(sake_mac::run::Progress::Over(end)) | Err(end) => {
                use sake_mac::end::End;
                Ok(Step::Over(match end {
                    End::Exited(code) => code,
                    End::Signaled(signal) => signal.number().saturating_add(128),
                    End::Refused(_) | End::ArgumentsTooLong | End::Unsupported(_) | End::Aborted(_) | End::Host(_) => {
                        eprintln!("sake: Mac: {end:?}");
                        NOT_EXITED
                    }
                }))
            }
        }
    }
}

type Session = sake_windows::Session<NativeHost, Reference>;

/// Windows の段。
pub(super) struct Windows {
    /// 終わったら `None`。
    session: Option<Box<Session>>,
    /// 標準入力の書く側を閉じた。
    closed: bool,
    /// 終わり方 (起動で終わった)。
    code: u8,
}

/// Windows のプログラムの終わり方の終了コード。
fn windows_code(outcome: &sake::run::Outcome) -> u8 {
    match &outcome.end {
        End::Exited { code, exception } => {
            if let Some(exception) = exception {
                eprintln!("sake: 処理されなかった例外 {exception:x?}");
            }
            code.to_le_bytes()[0]
        }
        end @ (End::Unsupported(_) | End::BadImage(_) | End::Hung | End::StepLimit | End::Halted | End::Cancelled | End::Limit(_) | End::Host(_) | End::Broken(_)) => {
            eprintln!("sake: Windows: {end:?} ({} 命令)", outcome.steps);
            NOT_EXITED
        }
    }
}

fn windows(host: NativeHost, path: &Path, arguments: &[String]) -> Result<Windows, ExitCode> {
    let usage = |message: String| {
        eprintln!("sake: {message}");
        ExitCode::from(USAGE)
    };
    let files = read_program(path).map_err(usage)?;
    let line = crate::join_arguments(arguments);
    let arguments = Arguments::new(&line).ok_or_else(|| usage("引数に制御文字がある".to_owned()))?;
    let started = files
        .with(|program| sake_windows::Session::start(host, Reference, program.listing(FontList::Supplied).with_arguments(arguments).with_stdin(Stdin::Fed), sake::run::Options::default(), Flow::default()))
        .map_err(usage)?;
    let stage = match started {
        Started::Running(session) => Windows { session: Some(Box::new(session)), closed: false, code: 0 },
        Started::Ended(ended) => Windows { session: None, closed: true, code: windows_code(&ended.outcome) },
    };
    Ok(stage)
}

impl Windows {
    /// 届いている入力を標準入力へ書く。実行が続けば、書いたかを返す。
    fn feed(&mut self, mut session: Session, input: &mut Source<'_>) -> Result<(Option<Session>, bool), ExitCode> {
        if self.closed || session.unread_stdin() >= CAPACITY {
            return Ok((Some(session), false));
        }
        let taken = input.take().map_err(|why| failed("標準入力", &why))?;
        let feed = match &taken {
            Taken::Bytes(bytes) => Feed::Bytes(bytes),
            Taken::Ended => Feed::Close,
            Taken::Nothing => return Ok((Some(session), false)),
        };
        match session.stdin(feed) {
            Fed::Running(next, written) => {
                session = next;
                if matches!(taken, Taken::Ended) || written == Written::Unread {
                    self.closed = true;
                    input.abandon();
                }
                Ok((Some(session), true))
            }
            Fed::Ended(ended) => {
                self.code = windows_code(&ended.outcome);
                Ok((None, true))
            }
        }
    }
}

impl Windows {
    fn step(&mut self, input: &mut Source<'_>) -> Result<Step, ExitCode> {
        let Some(session) = self.session.take() else { return Ok(Step::Over(self.code)) };
        let (Some(session), fed) = self.feed(*session, input)? else { return Ok(Step::Over(self.code)) };
        match session.advance(Slice { steps: SLICE, wait: Wait::Return }) {
            Advanced::Paused(mut session, pause) => {
                // 画面と音は、端末のパイプには出さない。
                while session.output().is_some() {}
                let step = match pause {
                    Pause::Budget | Pause::Backlog => Step::Ran,
                    Pause::Idle { .. } if fed => Step::Ran,
                    Pause::Idle { until: Some(until), .. } => Step::Sleeping(Span::from_nanos(until.nanos().saturating_sub(session.status().time.nanos()))),
                    Pause::Idle { until: None, .. } => Step::Starved,
                };
                self.session = Some(Box::new(session));
                Ok(step)
            }
            Advanced::Ended(ended) => Ok(Step::Over(windows_code(&ended.outcome))),
        }
    }
}
