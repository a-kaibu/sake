//! sake-prof のコマンド (引数は [`sake_prof::cli`])。
//!
//! - `run`: 実行ファイルを sake のネイティブのホストで計測して実行し、記録を書いて、時間の表を標準エラーへ出す。
//!   終了コードはゲストの終了コード (終了しなければ 125)。
//! - `top`・`folded`・`diff`: 記録を読み、標準出力へ書く。
//! - `flame`: フレームグラフの HTML を書く。

use std::path::Path;
use std::process::ExitCode;

use sake::end::End;
use sake::host::native::{MeterClock, NativeHost, read_program};
use sake::run::{Executor, Metered, Options, Outcome, Reference, run_program};
use sake_meter::profile::Profile;
use sake_meter::recorder::Recorder;
use sake_prof::alloc::Counting;
use sake_prof::cli::{Command, Engine, HELP, parse};
use sake_prof::report::{Weight, diff, folded, top};
use sake_wasm::TargetProfile;
use sake_wasm::dispatch::{Limits, Translator};
use sake_wasmi::Wasmi;

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// ゲストが終了しなかったときの終了コード。
const NOT_EXITED: u8 = 125;
/// 引数か入出力の誤り。
const USAGE: u8 = 2;

/// # 契約
/// - 前: なし
/// - 後: 引数を読んで実行したコマンドの終了コード。誤りは理由を標準エラーへ書いて USAGE
/// - 変える: 外のファイル
/// - 失敗: 変えうる 外のファイル — 書く途中で失敗すれば中身は書きかけ
fn main() -> ExitCode {
    let command = match parse(std::env::args().skip(1)) {
        Ok(command) => command,
        Err(message) => {
            eprintln!("sake-prof: {message}\n{HELP}");
            return ExitCode::from(USAGE);
        }
    };
    match execute(command) {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("sake-prof: {message}");
            ExitCode::from(USAGE)
        }
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: 記録か実行ファイルを読めない、記録の形でない、書けなければ、その理由
/// - 後: コマンドを実行した終了コード
/// - 変える: 外のファイル
/// - 失敗: 変えうる 外のファイル — 書く途中で失敗すれば中身は書きかけ
fn execute(command: Command) -> Result<u8, String> {
    match command {
        Command::Run { exe, out, engine, every, root, steps } => {
            let files = read_program(&exe)?;
            let root = root.unwrap_or_else(|| exe.parent().map(Path::to_path_buf).unwrap_or_default());
            let mut options = Options::default();
            if let Some(steps) = steps {
                options.step_limit = steps;
            }
            let recorder = Recorder::new(MeterClock::new(), Counting, every);
            let (outcome, profile) = files.with(|program| {
                let mut host = NativeHost::new(root);
                match engine {
                    Engine::Reference => measure(&mut host, Reference, recorder, program, options),
                    Engine::Baseline | Engine::Optimizing => {
                        let tiers = if engine == Engine::Baseline { TargetProfile::BASELINE } else { TargetProfile::OPTIMIZING };
                        let wasmi = Wasmi::new().map_err(|error| format!("wasmi を作れない: {error:?}"))?;
                        measure(&mut host, Translator::new(wasmi, tiers, Limits::DEFAULT), recorder, program, options)
                    }
                }
            })??;
            write(&out, &profile.write())?;
            eprint!("{}", top(&profile, Weight::Time, None, 25));
            eprintln!("sake-prof: 記録を {} に書いた", out.display());
            Ok(match outcome.end {
                End::Exited { code, .. } => code.to_le_bytes()[0],
                end @ (End::Unsupported(_) | End::BadImage(_) | End::Hung | End::StepLimit | End::Halted | End::Cancelled | End::Limit(_) | End::Host(_) | End::Broken(_)) => {
                    eprintln!("sake-prof: {end:?} ({} 命令)", outcome.steps);
                    NOT_EXITED
                }
            })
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
            let title = title.unwrap_or_else(|| profile.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default());
            write(&out, &sake_prof::flame::html(&read_profile(&profile)?, &title))?;
            eprintln!("sake-prof: フレームグラフを {} に書いた", out.display());
            Ok(0)
        }
        Command::Diff { base, new, by, rows } => {
            print!("{}", diff(&read_profile(&base)?, &read_profile(&new)?, by, rows));
            Ok(0)
        }
    }
}

/// `inner` で計測して実行し、結果と記録を返す。
///
/// # 契約
/// - 前: なし
/// - 後: `inner` を `recorder` で計測して `program` を終わるまで実行した結果と記録
/// - 変える: host
fn measure<X: Executor>(host: &mut NativeHost, inner: X, recorder: Recorder<MeterClock, Counting>, program: sake::run::Program<'_>, options: Options) -> Result<(Outcome, Profile), String> {
    let mut metered = Metered { inner, meter: recorder };
    let outcome = run_program(host, &mut metered, program, options);
    Ok((outcome, metered.meter.finish()))
}

/// # 契約
/// - 前: なし
/// - 拒む: 読めない、UTF-8 でない、記録の形でなければ、その理由
/// - 後: 読んだ記録
fn read_profile(path: &Path) -> Result<Profile, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    Profile::read(&text).map_err(|error| format!("{}: {error}", path.display()))
}

/// # 契約
/// - 前: なし
/// - 拒む: 書けなければ、その理由
/// - 後: ファイルの中身を `contents` にする
/// - 変える: 外のファイル
/// - 失敗: 変えうる 外のファイル — 書く途中で失敗すれば中身は書きかけ
fn write(path: &Path, contents: &str) -> Result<(), String> {
    std::fs::write(path, contents).map_err(|error| format!("{}: {error}", path.display()))
}
