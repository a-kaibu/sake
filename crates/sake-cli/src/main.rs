//! sake のコマンド。
//!
//! - `sake run <実行ファイル> [--root <ディレクトリ>] [--steps <上限>] [--speakers <virtual|none>]`:
//!   実行ファイルを、`--root` (既定は実行ファイルのあるディレクトリ) を C:\ として実行し、ゲストの
//!   終了コードで終わる。`--speakers none` はゲストから音の装置を無くす (既定は仮想の装置が一つ)。
//!   ゲストの終了以外の終わり方は標準エラーに書き、終了コード 125 で終わる。
//!   `--compat <互換設定>` は作品の互換設定 ([`sake::compat`]) を当てる。設定の対象 (SHA-256) と違う
//!   実行ファイルには当てずに止める。`--speakers` と一緒には使えない。`--codepage <932|1252>` は
//!   ゲストの既定の ANSI コードページ (既定は 932)。`--screen <1024x768|800x600|1280x720>` は
//!   ゲストから見える画面の大きさ (既定は 1024x768)。`--bench` はゲストが標準出力へ書く `BENCH-WAIT` の行に
//!   答えてクリックする ([`sake::host::bench`]、masu のベンチの台本と同じ手順)。
//! - どのコマンドも `--fonts <ディレクトリ>` で、そのディレクトリの .ttc・.ttf・.fon を機械のフォント
//!   ([`sake::run::MachineFont`]、Windows の Fonts) としてゲストへ添える。フォントは実行するものの一部 (記録の
//!   実行ファイルのハッシュに入る) なので、記録した実行の再生と縮小にも同じ `--fonts` を渡す。
//!   `--measured-font-list` は、書体の列挙の一覧を Windows 実機で測った全て ([`FontList::Measured`]) にする (既定は添えた
//!   フォントの面だけ)。実機の出力と比べるときに使い、これも実行するものの一部。
//! - どのコマンドも `-- [引数…]` で後の全てをゲストのコマンド行の引数にし、`--stdin <ファイル|->` でそのファイル (`-` は
//!   このコマンドの標準入力) の中身をゲストの標準入力のパイプに入れる (無ければゲストの標準入力は NUL)。どちらも実行するものの一部
//!   なので、記録した実行の再生と縮小にも同じものを渡す。
//! - `sake record <実行ファイル> <記録> [--root …] [--steps …] [--speakers …] [--compat …]`: `run` と同じく
//!   実行し、ホストとのやり取りを `<記録>` へ書く。
//! - `sake replay <実行ファイル> <記録>`: 記録を再生し、記録と同じ実行になったかを確かめる。
//!   同じなら 0、違えば 1 で終わる。
//! - `sake minimize <実行ファイル> <記録> <出力> [--keep-output <文字列>]`: 縮めた記録を `<出力>` へ書く。
//!   縮めた記録は、既定では同じ終わり方を、`--keep-output` なら出力にその文字列を含むことを保つ
//!   (元の記録がそれを満たさなければ 1 で終わる)。
//! - `sake agent <実行ファイル> [--root …] [--codepage …] [--screen …]`: 画面を文字の木で読み、部品を名指しで押す命令を
//!   標準入力から受ける ([`agent`])。
//!   実行ファイルが ELF なら、X11 を使う i386 の Linux の GUI アプリとして動かす (選択肢は `--mount` だけで、`--` の後がゲストの引数)。
//! - `sake linux [--env <名前>=<値>]… [--steps <上限>] [--mount <ゲストの名前>=<ホストの名前>]… <実行ファイル> [引数…]`: 静的リンクの i386 の Linux の実行ファイルを、
//!   このコマンドの標準入出力で動かす ([`linux`])。ゲストの終了コードで、シグナルなら 128 と番号の和で終わる。
//! - `sake mac [--steps <上限>] <実行ファイル> [引数…]`: Mac のコマンドを実行する ([`mac`])。
//! - `sake pipe <Linux の実行ファイル> [引数…] -- <Mac の実行ファイル> [引数…]`: 一つのカーネルでパイプにつなぐ ([`pipe`])。
//! - `sake prof …`: プロファイラー ([`sake_prof::command`]、docs/profiler.md)。
//! - `sake bench …`: 性能を数で守るゲート ([`sake_bench::command`]、docs/perf.md)。
//!
//! 大域のアロケータは確保を数える [`sake_prof::alloc::Counting`]: `sake prof` の記録と `sake bench` の確保の
//! 数はそれを読む。どのコマンドも同じ一つの実行ファイルなので、測る実行と測らない実行の機械語は同じ。

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (読む crate と読まない
// crate が混じると、Option などの篩型の形が crate ごとに食い違い、Flux が内部の誤りで止まる)。
#[cfg(flux)]
extern crate flux_core;

mod agent;
mod input;
mod linux;
mod mac;
mod mount;
mod net;
mod pipe;

use crate::mount::Mount;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sake::compat::{NotTarget, Profile};
use sake::end::End;
use sake_host_native::{NativeHost, read_fonts, read_program};
use sake::run::{Arguments, CodePage, FontList, Options, Outcome, PopupMenus, Program, Reference, Screen, Speakers, Stdin, join_arguments};
use sake_windows::run_program;
use sake::trace::{self, Keep, ReplayError, text};

#[global_allocator]
static ALLOCATOR: sake_prof::alloc::Counting = sake_prof::alloc::Counting;

/// ゲストの終了以外で終わったときの終了コード。
const NOT_EXITED: u8 = 125;
/// 引数の誤り。
const USAGE: u8 = 2;
/// 再生が記録と違った。
const MISMATCH: u8 = 1;

const HELP: &str = "使い方:
  sake run <実行ファイル> [--root <ディレクトリ>] [--steps <上限>] [--speakers <virtual|none>] [--codepage <932|1252>] [--screen <1024x768|800x600|1280x720>] [--compat <互換設定>] [--bench]
  sake record <実行ファイル> <記録> [--root <ディレクトリ>] [--steps <上限>] [--speakers <virtual|none>] [--codepage <932|1252>] [--screen <1024x768|800x600|1280x720>] [--compat <互換設定>] [--bench]
  sake replay <実行ファイル> <記録>
  sake minimize <実行ファイル> <記録> <出力> [--keep-output <文字列>]
  (run・record・replay・minimize は [--fonts <ディレクトリ>] で機械のフォントを、[--stdin <ファイル|->] で標準入力を、終わりの
   [-- <引数>…] でゲストの引数を渡し、[--measured-font-list] で書体の一覧を実機で測った全てにする。run と record の [--undrawn-menus] はポップアップメニューを絵を描かずに開く)
  sake agent <実行ファイル> [--root <ディレクトリ>] [--codepage <932|1252>] [--screen <1024x768|800x600|1280x720>] [--mount <ゲストの名前>=<ホストの名前>]…
  sake linux [--env <名前>=<値>]… [--steps <上限>] [--mount <ゲストの名前>=<ホストの名前>]… <実行ファイル> [引数…]
  sake pipe <実行ファイル> [引数…] -- <実行ファイル> [引数…] [-- …]
  sake prof <run|replay|top|folded|flame|report|triage|summary|diff|fetch> …   (docs/profiler.md)
  sake bench [--update] [--table <表>] [--only <シナリオ>] [--no-instructions] [--contracts <出力>]   (docs/perf.md)";

enum Command {
    Run { exe: Exe, root: Option<PathBuf>, steps: Option<u64>, speakers: Option<Speakers>, code_page: Option<CodePage>, screen: Option<Screen>, popup_menus: PopupMenus, compat: Option<PathBuf>, record: Option<PathBuf>, bench: bool },
    Agent { exe: Exe, root: Option<PathBuf>, code_page: Option<CodePage>, screen: Option<Screen>, mounts: Vec<Mount> },
    Replay { exe: Exe, trace: PathBuf },
    Minimize { exe: Exe, trace: PathBuf, out: PathBuf, keep: Keep },
}

/// 実行ファイルと、添える機械のフォントのディレクトリ (`--fonts`) と、書体の一覧 (`--measured-font-list`)、標準入力の中身の
/// ファイル (`--stdin`)、`--` の後の引数。
#[derive(Debug, PartialEq, Eq)]
struct Exe {
    path: PathBuf,
    fonts: Option<PathBuf>,
    font_list: FontList,
    stdin: Option<PathBuf>,
    arguments: Vec<String>,
}

/// コマンドと、その引数と選択肢。
fn parse(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let command = args.next().ok_or("コマンドがありません")?;
    let mut positional = Vec::new();
    let mut root = None;
    let mut steps = None;
    let mut speakers = None;
    let mut code_page = None;
    let mut screen = None;
    let mut compat = None;
    let mut keep_output = None;
    let mut bench = false;
    let mut popup_menus = PopupMenus::Unsupported;
    let mut fonts = None;
    let mut font_list = FontList::Supplied;
    let mut stdin = None;
    let mut arguments = Vec::new();
    let mut mounts = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--root" => root = Some(PathBuf::from(args.next().ok_or("--root の値がありません")?)),
            "--steps" => {
                let value = args.next().ok_or("--steps の値がありません")?;
                steps = Some(value.parse::<u64>().map_err(|error| format!("--steps の値 {value}: {error}"))?);
            }
            "--speakers" => {
                let value = args.next().ok_or("--speakers の値がありません")?;
                speakers = Some(Speakers::from_name(&value).ok_or(format!("--speakers の値 {value}: virtual か none"))?);
            }
            "--codepage" => {
                let value = args.next().ok_or("--codepage の値がありません")?;
                code_page = Some(CodePage::from_name(&value).ok_or(format!("--codepage の値 {value}: 932 か 1252"))?);
            }
            "--screen" => {
                let value = args.next().ok_or("--screen の値がありません")?;
                screen = Some(value.parse::<Screen>().map_err(|unknown| format!("--screen の値 {unknown}"))?);
            }
            "--mount" => mounts.push(Mount::parse(&args.next().ok_or("--mount の値がありません")?)?),
            "--keep-output" => keep_output = Some(args.next().ok_or("--keep-output の値がありません")?.into_bytes()),
            "--bench" => bench = true,
            "--undrawn-menus" => popup_menus = PopupMenus::Undrawn,
            "--fonts" => fonts = Some(PathBuf::from(args.next().ok_or("--fonts の値がありません")?)),
            "--measured-font-list" => font_list = FontList::Measured,
            "--compat" => compat = Some(PathBuf::from(args.next().ok_or("--compat の値がありません")?)),
            "--stdin" => stdin = Some(PathBuf::from(args.next().ok_or("--stdin の値がありません")?)),
            "--" => arguments.extend(args.by_ref()),
            _ => positional.push(PathBuf::from(arg)),
        }
    }
    if compat.is_some() && speakers.is_some() {
        return Err("--compat と --speakers は一緒に使えない (互換設定が音の装置を決める)".to_owned());
    }
    let options = root.is_some() || steps.is_some() || speakers.is_some() || code_page.is_some() || screen.is_some() || compat.is_some() || bench;
    let mut positional = positional.into_iter();
    let mut next = |what: &str| positional.next().ok_or(format!("{what}がありません"));
    let exe = |path: PathBuf| Exe { path, fonts: fonts.clone(), font_list, stdin: stdin.clone(), arguments: arguments.clone() };
    let parsed = match command.as_str() {
        "run" | "record" | "replay" if keep_output.is_some() => return Err("--keep-output は minimize だけで使う".to_owned()),
        "run" => Command::Run { exe: exe(next("実行ファイル")?), root, steps, speakers, code_page, screen, popup_menus, compat, record: None, bench },
        "record" => Command::Run { exe: exe(next("実行ファイル")?), record: Some(next("記録")?), root, steps, speakers, code_page, screen, popup_menus, compat, bench },
        "agent" if steps.is_some() || speakers.is_some() || compat.is_some() || bench || keep_output.is_some() => return Err("agent の選択肢は --root・--codepage・--screen・--fonts・--measured-font-list だけ".to_owned()),
        "agent" if stdin.as_deref() == Some(Path::new("-")) => return Err("agent の標準入力は命令に使う (--stdin - は使えない)".to_owned()),
        "agent" => Command::Agent { exe: exe(next("実行ファイル")?), root, code_page, screen, mounts },
        _ if !mounts.is_empty() => return Err("--mount は Linux の実行ファイル (linux と agent) だけで使う".to_owned()),
        "replay" | "minimize" if options => return Err(format!("{command} は記録の設定で実行する (--root・--steps・--speakers・--codepage・--screen・--compat・--bench は使えない)")),
        "replay" => Command::Replay { exe: exe(next("実行ファイル")?), trace: next("記録")? },
        "minimize" => {
            let keep = match keep_output {
                Some(text) if text.is_empty() => return Err("--keep-output の値が空".to_owned()),
                Some(text) => Keep::Output(text),
                None => Keep::End,
            };
            Command::Minimize { exe: exe(next("実行ファイル")?), trace: next("記録")?, out: next("出力")?, keep }
        }
        other => return Err(format!("知らないコマンド: {other}")),
    };
    match positional.next() {
        Some(extra) => Err(format!("余分な引数: {}", extra.display())),
        None => Ok(parsed),
    }
}

/// ファイルの中身。
fn read(path: &Path) -> Result<Vec<u8>, ExitCode> {
    std::fs::read(path).map_err(|error| {
        eprintln!("sake: {}: {error}", path.display());
        ExitCode::from(USAGE)
    })
}

/// 読んだ記録。
fn read_trace(path: &Path) -> Result<trace::Trace, ExitCode> {
    let bytes = read(path)?;
    let parsed = String::from_utf8(bytes).map_err(|_| ReplayError::Format { line: 0, reason: "UTF-8 でない" }).and_then(|text| text::parse(&text));
    parsed.map_err(|error| {
        eprintln!("sake: {}: {error:?}", path.display());
        ExitCode::from(USAGE)
    })
}

/// ファイルの中身を `contents` にする。
fn write(path: &Path, contents: &str) -> Result<(), ExitCode> {
    std::fs::write(path, contents).map_err(|error| {
        eprintln!("sake: {}: {error}", path.display());
        ExitCode::from(USAGE)
    })
}

/// 互換設定を読んで実行の設定へ当てる。
fn with_compat(path: &Path, image: &[u8], options: Options) -> Result<Options, ExitCode> {
    let bytes = read(path)?;
    let fail = |message: String| {
        eprintln!("sake: {}: {message}", path.display());
        ExitCode::from(USAGE)
    };
    let text = String::from_utf8(bytes).map_err(|_| fail("UTF-8 でない".to_owned()))?;
    let profile = Profile::parse(&text).map_err(|error| fail(format!("{} 行目: {}", error.line, error.reason)))?;
    profile.apply(image, options).map_err(|NotTarget| fail("実行ファイルが互換設定の対象 (sha256) と違う".to_owned()))
}

/// 実行の終わり方を、このコマンドの終了コードにする。
fn finish(outcome: &Outcome) -> ExitCode {
    match &outcome.end {
        End::Exited { code, exception } => {
            if let Some(exception) = exception {
                eprintln!("sake: 処理されなかった例外 {exception:x?}");
            }
            // ホストの終了コードは 8 ビットに切り詰められる。
            ExitCode::from(code.to_le_bytes()[0])
        }
        end @ (End::Unsupported(_)
        | End::BadImage(_)
        | End::Hung
        | End::StepLimit
        | End::Halted
        | End::Cancelled
        | End::Limit(_)
        | End::Host(_)
        | End::Broken(_)) => {
            eprintln!("sake: {end:?} ({} 命令)", outcome.steps);
            ExitCode::from(NOT_EXITED)
        }
    }
}

/// 標準入力の中身を、ファイルか、`-` ならこのコマンドの標準入力の終わりまで読む。
fn read_stdin(path: &Path) -> Result<Vec<u8>, ExitCode> {
    if path != Path::new("-") {
        return read(path);
    }
    let mut bytes = Vec::new();
    let read = std::io::Read::read_to_end(&mut std::io::stdin().lock(), &mut bytes);
    match read {
        Ok(_) => Ok(bytes),
        Err(error) => {
            eprintln!("sake: 標準入力: {error}");
            Err(ExitCode::from(USAGE))
        }
    }
}

/// 実行ファイル `exe` と同じディレクトリの DLL (と `--fonts` の機械のフォント、`--stdin` の標準入力、`--` の後の引数) を読み、実行するもの ([`Program`]) として `use_it` へ渡す。
fn with_program<R>(exe: &Exe, use_it: impl FnOnce(Program<'_>) -> Result<R, ExitCode>) -> Result<R, ExitCode> {
    let usage = |message: String| {
        eprintln!("sake: {message}");
        ExitCode::from(USAGE)
    };
    let mut files = read_program(&exe.path).map_err(usage)?;
    if let Some(dir) = &exe.fonts {
        files.fonts = read_fonts(dir).map_err(usage)?;
    }
    let stdin = exe.stdin.as_deref().map(read_stdin).transpose()?;
    let line = join_arguments(&exe.arguments);
    let arguments = Arguments::new(&line).ok_or_else(|| usage("引数に制御文字がある".to_owned()))?;
    let stdin = stdin.as_deref().map_or(Stdin::Nul, Stdin::Pipe);
    files.with(|program| use_it(program.listing(exe.font_list).with_arguments(arguments).with_stdin(stdin))).map_err(usage)?
}

/// X11 を使う Linux の実行ファイルを、画面を読んで動かす。
fn agent_linux(exe: &Exe, mounts: &[Mount]) -> Result<ExitCode, ExitCode> {
    let contents = read(&exe.path)?;
    use sake::host::Clock as _;
    let mut host = NativeHost::new(PathBuf::new()).with_virtual_clock().with_output_on_stderr();
    let failed = |message: String| {
        eprintln!("sake: {message}");
        ExitCode::from(NOT_EXITED)
    };
    let words = agent::linux::command_line(&exe.path, &exe.arguments).map_err(failed)?;
    let mut disk = agent::linux::disk(host.wall(), &words, &contents, mounts).map_err(failed)?;
    let started = agent::linux::start(&mut host, &mut disk, &words, sake_linux::run::Options::default()).map_err(failed)?;
    match agent::serve(started, std::io::stdin().lock(), std::io::stdout().lock()) {
        Ok(None) => Ok(ExitCode::SUCCESS),
        Ok(Some(ended)) => Ok(ended.code()),
        Err(error) => {
            eprintln!("sake: {error}");
            Err(ExitCode::from(USAGE))
        }
    }
}

/// Mac の実行ファイルの `agent`。
fn agent_mac(exe: &Exe) -> Result<ExitCode, ExitCode> {
    let contents = read(&exe.path)?;
    let host = NativeHost::new(PathBuf::new()).with_virtual_clock().with_output_on_stderr();
    let path = exe.path.to_string_lossy();
    let mut arguments: Vec<&[u8]> = vec![path.as_bytes()];
    arguments.extend(exe.arguments.iter().map(String::as_bytes));
    let files = sake_mac::home::files().map_err(|failure| {
        eprintln!("sake: 標準の記述子: {failure:?}");
        ExitCode::from(USAGE)
    })?;
    let program = sake_mac::run::Program { exe: &contents, contents: sake_mac::stack::Contents { path: path.as_bytes(), arguments: &arguments, environment: &[] } };
    let started = agent::mac::start(host, files, program, sake_mac::run::Options::default());
    match agent::serve(started, std::io::stdin().lock(), std::io::stdout().lock()) {
        Ok(None) => Ok(ExitCode::SUCCESS),
        Ok(Some(ended)) => Ok(agent::mac::code(*ended)),
        Err(error) => {
            eprintln!("sake: {error}");
            Err(ExitCode::from(USAGE))
        }
    }
}

/// run は実行して終わり方の終了コード、record は記録も書く。replay と minimize は記録と同じなら成功、違えば MISMATCH。
fn execute(command: Command) -> Result<ExitCode, ExitCode> {
    match command {
        Command::Run { exe, root, steps, speakers, code_page, screen, popup_menus, compat, record, bench } => with_program(&exe, |program| {
            let root = root.unwrap_or_else(|| exe.path.parent().map_or_default(PathBuf::from));
            let host = if bench { NativeHost::new(root).with_bench() } else { NativeHost::new(root) };
            let mut options = Options::default();
            if let Some(steps) = steps {
                options.step_limit = steps;
            }
            if let Some(speakers) = speakers {
                options.speakers = speakers;
            }
            if let Some(code_page) = code_page {
                options.code_page = code_page;
            }
            if let Some(screen) = screen {
                options.screen = screen;
            }
            options.popup_menus = popup_menus;
            if let Some(path) = compat {
                options = with_compat(&path, program.exe, options)?;
            }
            let outcome = match record {
                None => {
                    let mut host = host;
                    run_program(&mut host, &mut Reference, program, options)
                }
                Some(path) => {
                    let (outcome, recorded, _) = sake_windows::trace::record(host, &mut Reference, program, options);
                    write(&path, &text::write(&recorded))?;
                    outcome
                }
            };
            // ベンチは台本の終わり (`BENCH-END`) でホストが止める。それは成功。
            if bench && outcome.end == End::Halted {
                eprintln!("sake: ベンチの台本が終わった ({} 命令)", outcome.steps);
                return Ok(ExitCode::SUCCESS);
            }
            Ok(finish(&outcome))
        }),
        Command::Agent { exe, root, code_page, screen, mounts } if agent::linux::is_elf(&exe.path) => {
            if root.is_some() || code_page.is_some() || screen.is_some() || exe.fonts.is_some() || exe.stdin.is_some() || exe.font_list == FontList::Measured {
                eprintln!("sake: Linux の実行ファイルの agent に選択肢は無い (引数だけを -- の後に書く)");
                return Err(ExitCode::from(USAGE));
            }
            agent_linux(&exe, &mounts)
        }
        Command::Agent { exe, root, code_page, screen, mounts } if agent::mac::is_macho(&exe.path) => {
            if root.is_some() || code_page.is_some() || screen.is_some() || !mounts.is_empty() || exe.fonts.is_some() || exe.stdin.is_some() || exe.font_list == FontList::Measured {
                eprintln!("sake: Mac の実行ファイルの agent に選択肢は無い (引数だけを -- の後に書く)");
                return Err(ExitCode::from(USAGE));
            }
            agent_mac(&exe)
        }
        Command::Agent { mounts, .. } if !mounts.is_empty() => {
            eprintln!("sake: --mount は Linux の実行ファイルだけで使う");
            Err(ExitCode::from(USAGE))
        }
        Command::Agent { exe, root, code_page, screen, .. } => with_program(&exe, |program| {
            let root = root.unwrap_or_else(|| exe.path.parent().map_or_default(PathBuf::from));
            let host = NativeHost::new(root).with_virtual_clock().with_output_on_stderr();
            // 画面の木で操作するので、絵の描けないポップアップメニューも開く。
            let mut options = Options { popup_menus: PopupMenus::Undrawn, ..Options::default() };
            if let Some(code_page) = code_page {
                options.code_page = code_page;
            }
            if let Some(screen) = screen {
                options.screen = screen;
            }
            match agent::serve(agent::windows::start(host, program, options), std::io::stdin().lock(), std::io::stdout().lock()) {
                Ok(None) => Ok(ExitCode::SUCCESS),
                Ok(Some(ended)) => Ok(finish(&ended.outcome)),
                Err(error) => {
                    eprintln!("sake: {error}");
                    Err(ExitCode::from(USAGE))
                }
            }
        }),
        Command::Replay { exe, trace: path } => with_program(&exe, |program| {
            let recorded = read_trace(&path)?;
            match recorded.header.options().and_then(|options| sake_windows::trace::replay(&recorded, &mut Reference, program, options)) {
                Ok(outcome) => {
                    eprintln!("sake: 記録と同じ実行 ({:?}、{} 命令、{} のやり取り)", outcome.end, outcome.steps, recorded.events.len());
                    Ok(ExitCode::SUCCESS)
                }
                Err(error) => {
                    eprintln!("sake: 記録と違う: {error:?}");
                    Ok(ExitCode::from(MISMATCH))
                }
            }
        }),
        Command::Minimize { exe, trace: path, out, keep } => with_program(&exe, |program| {
            let recorded = read_trace(&path)?;
            match recorded.header.options().and_then(|options| sake_windows::trace::minimize(&recorded, &mut Reference, program, options, &keep)) {
                Ok(minimized) => {
                    write(&out, &text::write(&minimized))?;
                    eprintln!("sake: {} から {} のやり取りへ ({})", recorded.events.len(), minimized.events.len(), minimized.end);
                    Ok(ExitCode::SUCCESS)
                }
                Err(error) => {
                    eprintln!("sake: 記録を再生できない: {error:?}");
                    Ok(ExitCode::from(MISMATCH))
                }
            }
        }),
    }
}

/// 最初の引数が `linux`・`mac`・`prof`・`bench` なら残りの引数でそのコマンドを実行した終了コード。他は、引数を読めなければ使い方を標準エラーへ書いて使い方の誤り。読めればコマンドを実行した終了コード。
fn main() -> ExitCode {
    // `std::env::args` は UTF-8 でない引数 (CP932 の名前の実行ファイルなど) で panic する
    // (clippy.toml の disallowed-methods)。読めない引数は使い方の誤りにする。
    let args = match std::env::args_os().skip(1).map(std::ffi::OsString::into_string).collect::<Result<Vec<String>, _>>() {
        Ok(args) => args,
        Err(arg) => {
            eprintln!("sake: 引数 {} が UTF-8 でない (名前を UTF-8 にする)", arg.display());
            return ExitCode::from(USAGE);
        }
    };
    if let Some((command, rest)) = args.split_first() && command == "pipe" {
        return match pipe::main(rest) {
            Ok(code) | Err(code) => code,
        };
    }
    if let Some((command, rest)) = args.split_first() && command == "mac" {
        return match mac::main(rest) {
            Ok(code) | Err(code) => code,
        };
    }
    let mut args = args.into_iter().peekable();
    match args.peek().map(String::as_str) {
        Some(sake_prof::command::COMMAND) => return sake_prof::command::main(args.skip(1)),
        Some(sake_bench::command::COMMAND) => return sake_bench::command::main(args.skip(1)),
        Some(linux::COMMAND) => return linux::main(args.skip(1)),
        _ => {}
    }
    let command = match parse(args) {
        Ok(command) => command,
        Err(message) => {
            eprintln!("sake: {message}\n{HELP}\n{}", mac::HELP);
            return ExitCode::from(USAGE);
        }
    };
    match execute(command) {
        Ok(code) | Err(code) => code,
    }
}
