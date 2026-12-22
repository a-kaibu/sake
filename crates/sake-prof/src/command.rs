//! `sake prof` のコマンド (引数は [`crate::cli`])。sake-cli の `sake` が `prof` の後の引数を [`main`] へ渡す。
//! 確保の数は大域のアロケータ [`crate::alloc::Counting`] から読むので、`sake` はそれを `#[global_allocator]` にする。
//!
//! - `run`: 実行ファイルを sake のネイティブのホストで計測して実行し、記録を書いて、triage の JSON を標準エラーへ出す。
//!   `--record` ならホストとのやり取りを sake の記録 (sake-trace) へも書く。終了コードはゲストの終了コード
//!   (終了しなければ 125。`--bench` か `--scenes` で台本を終えたなら 0)。
//! - `replay`: sake の記録を再生しながら計測する (同じ入力で前後を比べる)。記録と違えば 3。
//! - `triage`・`top`・`folded`・`diff`・`summary`: 記録を読み、標準出力へ書く。`run` と `replay` は終わると triage の JSON を標準エラーへ書く。
//! - `flame`・`report`: フレームグラフ・レポートの HTML を書く。
//! - `fetch`: VN Mirror Archive の体験版を落として展開し、場所と実行ファイルを出す ([`fetch`])。

use std::path::Path;
use std::process::ExitCode;

use sake::end::End;
use sake_host_native::scenes::Scenes;
use sake_host_native::{MeterClock, NativeHost, read_fonts, read_program};
use sake::run::{Executor, Metered, Options, Outcome, Program, Reference, run_program};
use sake::trace::{self, ReplayError, Trace, text};
use sake_meter::capture::Capture;
use sake_meter::profile::Profile;
use sake_meter::recorder::Recorder;
use crate::alloc::Counting;
use crate::fetch;
use crate::cli::{Command, DEFAULT_TRIAGE_ROWS, Device, Engine, HELP, HostClock, Measure, parse};
use crate::triage::triage;
use crate::mirror::{Archive, find, line};
use crate::report::{diff, folded, top};
use crate::summary::{diff_measures, summary};
use sake_wasm::TargetProfile;
use sake_wasm::dispatch::{Limits, Translator};
use sake_wasmi::Wasmi;

/// `sake` のこのコマンドの名前。
pub const COMMAND: &str = "prof";
/// ゲストが終了しなかったときの終了コード。
const NOT_EXITED: u8 = 125;
/// 引数か入出力の誤り。
const USAGE: u8 = 2;
/// 再生が記録と違った。
const MISMATCH: u8 = 3;
/// `fetch --list` で並べる行の上限。
const LIST_ROWS: usize = 50;

/// # 契約
/// - 後: 引数 `args` (`prof` の後) を読んで実行したコマンドの終了コード。誤りは理由を標準エラーへ書いて USAGE
/// - 変える: 外のファイル
/// - 失敗: 変えうる 外のファイル — 書く途中で失敗すれば中身は書きかけ
pub fn main(args: impl Iterator<Item = String>) -> ExitCode {
    let command = match parse(args) {
        Ok(command) => command,
        Err(message) => {
            eprintln!("sake prof: {message}\n{HELP}");
            return ExitCode::from(USAGE);
        }
    };
    match execute(command) {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("sake prof: {message}");
            ExitCode::from(USAGE)
        }
    }
}

/// 計測した実行の進め方 (そのまま実行するか、記録しながらか、記録を再生しながらか)。
enum Drive<'t> {
    /// ネイティブのホストで実行する。`record` があればやり取りを記録して書く。
    /// 場面の台本なら、着いた画面と報告を `shots` に置く。
    Run { host: Box<NativeHost>, options: Options, record: Option<&'t Path>, shots: Option<&'t Path> },
    /// 記録を再生する。
    Replay { trace: &'t Trace, options: Options },
    /// 記録を、記録した実行器と違う実行器で再生する。
    Cross { trace: &'t Trace, options: Options },
}

impl Drive<'_> {
    /// `executor` で `program` を進める。
    ///
    /// # 契約
    /// - 拒む: 記録か場面の報告を書けないか、再生が記録と違えば理由 (違いは MISMATCH の印を付ける)
    /// - 後: 実行の結果
    /// - 変える: 外のファイル (記録と場面の報告)
    /// - 失敗: 変えうる 外のファイル — 記録は実行し終えてから書く
    fn go<X: Executor>(self, executor: &mut X, program: Program<'_>) -> Result<Outcome, Failure> {
        match self {
            Drive::Run { mut host, options, record, shots } => {
                let (outcome, host) = match record {
                    None => (run_program(&mut *host, executor, program, options), host),
                    Some(path) => {
                        let (outcome, recorded, host) = trace::record(*host, executor, program, options);
                        write(path, text::write(&recorded)).map_err(Failure::Usage)?;
                        eprintln!("sake prof: sake の記録を {} に書いた ({} のやり取り)", path.display(), recorded.events.len());
                        (outcome, Box::new(host))
                    }
                };
                if let (Some(dir), Some(scenes)) = (shots, host.scenes()) {
                    std::fs::create_dir_all(dir).map_err(|error| Failure::Usage(format!("{}: {error}", dir.display())))?;
                    for (name, bytes) in crate::shots::files(scenes, &outcome.end, outcome.steps) {
                        write(&dir.join(name), bytes).map_err(Failure::Usage)?;
                    }
                }
                Ok(outcome)
            }
            Drive::Replay { trace, options } => trace::replay(trace, executor, program, options).map_err(|error| Failure::Mismatch(format!("記録と違う: {error:?}"))),
            Drive::Cross { trace, options } => trace::cross_replay(trace, executor, program, options).map_err(|error| Failure::Mismatch(format!("記録した実行器の実行と違う: {error:?}"))),
        }
    }
}

/// 失敗の種類 (終了コードを分ける)。
enum Failure {
    /// 引数か入出力の誤り。
    Usage(String),
    /// 再生が記録と違った。
    Mismatch(String),
}

/// 計測の仕方 `measure` の記録するもの。
///
/// # 契約
/// - 後: 標本の間隔と、`--args` の型と回数で引数を記録する記録するもの
fn recorder(measure: &Measure) -> Recorder<MeterClock, Counting> {
    let capture = measure.args.as_deref().map_or_else(Capture::none, |patterns| Capture::new(patterns, measure.args_limit));
    Recorder::new(MeterClock::new(), Counting, measure.every).with_capture(capture)
}

/// 計測して進め、記録を書いて表を出す。
///
/// # 契約
/// - 拒む: 実行ファイルか `--fonts` の機械のフォントを読めない、wasmi を作れない、記録を書けない、再生が記録と違えば理由
/// - 後: 実行の結果 (記録は `measure.out` に書いた)
/// - 変える: 外のファイル
/// - 失敗: 変えうる 外のファイル — 書く途中で失敗すれば中身は書きかけ
fn measured(exe: &Path, measure: &Measure, drive: Drive<'_>) -> Result<Outcome, Failure> {
    let mut files = read_program(exe).map_err(Failure::Usage)?;
    if let Some(dir) = &measure.fonts {
        files.fonts = read_fonts(dir).map_err(Failure::Usage)?;
    }
    let (outcome, profile) = files
        .with(|program| {
            let recorder = recorder(measure);
            match measure.engine {
                Engine::Reference => with_meter(Reference, recorder, program, drive),
                Engine::Baseline | Engine::Optimizing => {
                    let tiers = if measure.engine == Engine::Baseline { TargetProfile::BASELINE } else { TargetProfile::OPTIMIZING };
                    let wasmi = Wasmi::new().map_err(|error| Failure::Usage(format!("wasmi を作れない: {error:?}")))?;
                    with_meter(sake_jit::Jit(Translator::new(wasmi, tiers, Limits::DEFAULT)), recorder, program, drive)
                }
            }
        })
        .map_err(Failure::Usage)??;
    write(&measure.out, profile.write()).map_err(Failure::Usage)?;
    eprint!("{}", triage(&profile, DEFAULT_TRIAGE_ROWS));
    eprintln!("sake prof: 記録を {} に書いた", measure.out.display());
    Ok(outcome)
}

/// `inner` を `recorder` で計測して進め、結果と記録を返す。
///
/// # 契約
/// - 拒む: [`Drive::go`] の拒み
/// - 後: 計測して進めた結果と記録
/// - 変える: 外のファイル (記録)
fn with_meter<X: Executor>(inner: X, recorder: Recorder<MeterClock, Counting>, program: Program<'_>, drive: Drive<'_>) -> Result<(Outcome, Profile), Failure> {
    let mut metered = Metered { inner, meter: recorder };
    let outcome = drive.go(&mut metered, program)?;
    Ok((outcome, metered.meter.finish()))
}

/// 実行の終わり方を、このコマンドの終了コードにする。
///
/// # 契約
/// - 後: 終了したなら終了コードの下位 8 ビット。台本の終わり (`scripted` で Halted) なら 0。他は終わり方を標準エラーへ書いて NOT_EXITED
fn finish(outcome: &Outcome, scripted: bool) -> u8 {
    match &outcome.end {
        End::Exited { code, .. } => code.to_le_bytes()[0],
        End::Halted if scripted => {
            eprintln!("sake prof: 台本が終わった ({} 命令)", outcome.steps);
            0
        }
        end @ (End::Unsupported(_) | End::BadImage(_) | End::Hung | End::StepLimit | End::Halted | End::Cancelled | End::Limit(_) | End::Host(_) | End::Broken(_)) => {
            eprintln!("sake prof: {end:?} ({} 命令)", outcome.steps);
            NOT_EXITED
        }
    }
}

/// # 契約
/// - 拒む: 読めなければ理由
/// - 後: 読んだ sake の記録
fn read_trace(path: &Path) -> Result<Trace, String> {
    read_text(path, text::parse)
}

/// # 契約
/// - 拒む: 読めないか、UTF-8 でないか、`parse` が拒めば、道筋と理由
/// - 後: ファイル `path` のテキストを `parse` で読んだもの
fn read_text<T>(path: &Path, parse: impl FnOnce(&str) -> Result<T, ReplayError>) -> Result<T, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let parsed = String::from_utf8(bytes).map_err(|_| ReplayError::Format { line: 0, reason: "UTF-8 でない" }).and_then(|text| parse(&text));
    parsed.map_err(|error| format!("{}: {error:?}", path.display()))
}

/// # 契約
/// - 拒む: 記録か実行ファイルを読めない、記録の形でない、書けない、体験版を取れなければ、その理由
/// - 後: コマンドを実行した終了コード
/// - 変える: 外のファイル
/// - 失敗: 変えうる 外のファイル — 書く途中で失敗すれば中身は書きかけ
fn execute(command: Command) -> Result<u8, String> {
    let failure = |result: Result<u8, Failure>| match result {
        Ok(code) => Ok(code),
        Err(Failure::Usage(message)) => Err(message),
        Err(Failure::Mismatch(message)) => {
            eprintln!("sake prof: {message}");
            Ok(MISMATCH)
        }
    };
    match command {
        Command::Run { exe, measure, root, steps, code_page, screen, device, record, clock } => {
            let root = root.unwrap_or_else(|| exe.parent().map_or_default(Path::to_path_buf));
            let host = NativeHost::new(root);
            let shots = if let Device::Scenes { shots, .. } = &device { Some(shots.clone()) } else { None };
            let scripted = device == Device::Bench || shots.is_some();
            let host = match device {
                Device::Absent => host,
                Device::Bench => host.with_bench(),
                Device::Script(path) => host.with_script(read_text(&path, text::inputs)?),
                Device::Scenes { program, .. } => {
                    let text = std::fs::read_to_string(&program).map_err(|error| format!("{}: {error}", program.display()))?;
                    host.with_scenes(Scenes::read(&text).map_err(|error| format!("{}: {error}", program.display()))?)
                }
            };
            let host = match clock {
                HostClock::Real => host,
                HostClock::Virtual => host.with_virtual_clock(),
            };
            let defaults = Options::default();
            let options = Options { step_limit: steps.unwrap_or(defaults.step_limit), code_page: code_page.unwrap_or(defaults.code_page), screen: screen.unwrap_or(defaults.screen), ..defaults };
            failure(measured(&exe, &measure, Drive::Run { host: Box::new(host), options, record: record.as_deref(), shots: shots.as_deref() }).map(|outcome| finish(&outcome, scripted)))
        }
        Command::Replay { exe, trace: path, measure, cross } => {
            let recorded = read_trace(&path)?;
            let options = recorded.header.options().map_err(|error| format!("{}: {error:?}", path.display()))?;
            let drive = if cross { Drive::Cross { trace: &recorded, options } } else { Drive::Replay { trace: &recorded, options } };
            failure(measured(&exe, &measure, drive).map(|outcome| {
                eprintln!("sake prof: 記録と同じ実行 ({:?}、{} 命令、{} のやり取り)", outcome.end, outcome.steps, recorded.events.len());
                0
            }))
        }
        Command::Top { profile, by, kind, rows } => {
            print!("{}", top(&read_profile(&profile)?, by, kind.as_deref(), rows));
            Ok(0)
        }
        Command::Folded { profile, by } => {
            print!("{}", folded(&read_profile(&profile)?, by));
            Ok(0)
        }
        Command::Flame { profile, out, title } => {
            let title = title.unwrap_or_else(|| file_name(&profile));
            write(&out, crate::flame::html(&read_profile(&profile)?, &title))?;
            eprintln!("sake prof: フレームグラフを {} に書いた", out.display());
            Ok(0)
        }
        Command::Report { profile, out, title } => {
            let title = title.unwrap_or_else(|| file_name(&profile));
            write(&out, crate::page::html(&read_profile(&profile)?, &title))?;
            eprintln!("sake prof: レポートを {} に書いた", out.display());
            Ok(0)
        }
        Command::Triage { profile, rows } => {
            print!("{}", triage(&read_profile(&profile)?, rows));
            Ok(0)
        }
        Command::Summary { profile } => {
            print!("{}", summary(&read_profile(&profile)?));
            Ok(0)
        }
        Command::Diff { base, new, by, rows } => {
            let (base, new) = (read_profile(&base)?, read_profile(&new)?);
            print!("{}", diff_measures(&base, &new));
            print!("{}", diff(&base, &new, by, rows));
            Ok(0)
        }
        Command::Fetch { query, list, refresh, cache } => {
            let cache = fetch::cache_dir(cache);
            let entries = fetch::entries(&cache, refresh)?;
            let found = find(&entries, &query);
            if list || found.len() != 1 {
                for entry in found.iter().take(LIST_ROWS) {
                    println!("{}", line(entry));
                }
                if found.len() > LIST_ROWS {
                    println!("… ほか {} 件", found.len().saturating_sub(LIST_ROWS));
                }
                return match (list, found.len()) {
                    (true, _) => Ok(0),
                    (false, 0) => Err(format!("「{query}」に当たる体験版が無い")),
                    (false, count) => Err(format!("「{query}」に {count} 件当たる。SHA-256 の頭か、もっと長い語で一つに絞る")),
                };
            }
            let Some(entry) = found.first() else { return Err(format!("「{query}」に当たる体験版が無い")) };
            eprintln!("sake prof: {}", line(entry));
            let file = fetch::download(&cache, entry)?;
            let dir = fetch::extract(&cache, entry, &file)?;
            println!("{}", dir.display());
            for (exe, size) in fetch::executables(&dir) {
                println!("{size:>12} {}", exe.display());
            }
            if Archive::of(&entry.filename) == Archive::Plain {
                eprintln!("sake prof: 書庫でないのでそのまま置いた");
            }
            Ok(0)
        }
    }
}

/// パスのファイル名 (題の既定)。
///
/// # 契約
/// - 後: ファイル名の文。無ければ空
fn file_name(path: &Path) -> String {
    path.file_name().map_or_default(|name| name.to_string_lossy().into_owned())
}

/// # 契約
/// - 拒む: 読めない、UTF-8 でない、記録の形でなければ、その理由
/// - 後: 読んだ記録
fn read_profile(path: &Path) -> Result<Profile, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    Profile::read(&text).map_err(|error| format!("{}: {error}", path.display()))
}

/// # 契約
/// - 拒む: 書けなければ、その理由
/// - 後: ファイルの中身を `contents` にする
/// - 変える: 外のファイル
/// - 失敗: 変えうる 外のファイル — 書く途中で失敗すれば中身は書きかけ
fn write(path: &Path, contents: impl AsRef<[u8]>) -> Result<(), String> {
    std::fs::write(path, contents).map_err(|error| format!("{}: {error}", path.display()))
}
