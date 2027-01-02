//! 実行の記録・再生・縮小。ネイティブの `sake record`・`sake replay`・`sake minimize` と同じ記録を読み書きする。記録と再生の実行器は
//! [`sake_run`] と同じく選び (ネイティブのコマンドは参照実行器)、[`sake_metered`] の後なら計測もする (`sake prof run --record`・`sake prof replay`)。
//!
//! どの関数も、そのコマンドの終了コードを返し、標準エラーに書く文を出力の領域へ置く。

use sake_node_core::given::Given;
use sake_trace::{Keep, ReplayError, Trace, text};

use super::measured::metered;
use super::driven::driven;
use super::program::{Refusal, applied, placed};
use super::unix::fresh;
use super::*;

/// 記録と違う (`sake replay` と `sake minimize`)。
const MISMATCH: u32 = 1;
/// 指定か記録が使えない。
const USAGE: u32 = 2;
/// 実行が終了コードを持たずに終わった。
const NOT_EXITED: u32 = 125;

/// 次の [`sake_replay`] か [`sake_minimize`] が読む記録の領域を `len` バイトにし、その先頭を返す (JavaScript が記録のファイルを書く)。
///
/// # 契約
/// - 後: 記録の領域を 0 の `len` バイトにし、その先頭を返す @test(a_run_recorded_on_node_replays_and_minimizes_on_both_hosts)
#[unsafe(no_mangle)]
pub extern "C" fn sake_recorded(len: usize) -> *mut u8 {
    TRACE.with(|trace| fresh(trace, len))
}

/// 直前の [`sake_record`] か [`sake_minimize`] の記録を出力の領域へ移し、そのバイト数を返す。
///
/// # 契約
/// - 後: 持っていた記録 (無ければ空) を出力の領域へ書き、記録の領域を空にして、そのバイト数を返す @test(a_run_recorded_on_node_replays_and_minimizes_on_both_hosts)
#[unsafe(no_mangle)]
pub extern "C" fn sake_trace() -> usize {
    let trace = TRACE.with(taken);
    set_output_bytes(&trace);
    trace.len()
}

/// 次の [`sake_record`] か [`sake_replay`] を [`sake_run_profiled`] と同じく計測する。`every` は標本の間隔 (0 なら取らない)。
/// 記録は [`sake_profile`] が出力の領域へ移す。
///
/// # 契約
/// - 後: 次の sake_record か sake_replay だけを、この間隔で計測する @test(a_recorded_run_is_profiled_and_replayed_on_node)
#[unsafe(no_mangle)]
pub extern "C" fn sake_metered(every: u64) {
    METER.with(|meter| meter.set(Metering::On(NonZeroU64::new(every))));
}

/// 記録か再生を計測するか。
#[derive(Clone, Copy, Debug, Default)]
pub(super) enum Metering {
    /// しない。
    #[default]
    Off,
    /// する。標本の間隔 (取らないなら `None`)。
    On(Option<NonZeroU64>),
}

/// 記録と再生の仕方。
enum Drive<'t> {
    /// 置かれた指定のホスト ([`driven`]) で実行して記録する。
    Record { options: Options, host: Box<JsHost> },
    /// 記録を再生する。`cross` なら記録と違う実行器で。
    Replay { recorded: &'t Trace, cross: bool },
}

/// 実行した結果。
enum Driven {
    /// 実行の結果とその記録。
    Recorded(Outcome, Box<Trace>),
    /// 再生の結果。
    Replayed(Result<Outcome, ReplayError>),
}

impl Drive<'_> {
    /// `executor` で `program` を進める。
    fn go<X: Executor>(self, executor: &mut X, program: Program<'_>) -> Driven {
        match self {
            Drive::Record { options, host } => {
                let (outcome, trace, _) = sake_windows::trace::record(*host, executor, program, options);
                Driven::Recorded(outcome, Box::new(trace))
            }
            Drive::Replay { recorded, cross } => Driven::Replayed(recorded.header.options().and_then(|options| {
                if cross { sake_windows::trace::cross_replay(recorded, executor, program, options) } else { sake_windows::trace::replay(recorded, executor, program, options) }
            })),
        }
    }

    /// 番号 `translate` ([`sake_run`] と同じ) の実行器で `program` を進める。[`sake_metered`] の後なら計測する。
    fn run(self, translate: u32, program: Program<'_>) -> Result<Driven, Refusal> {
        let meter = METER.with(Cell::take);
        let Some(profile) = target(translate)? else { return Ok(self.on(Reference, meter, program)) };
        Ok(self.on(&mut translator(profile)?, meter, program))
    }

    /// `executor` で、`meter` に従って計測して進める。
    fn on<X: Executor>(self, mut executor: X, meter: Metering, program: Program<'_>) -> Driven {
        match meter {
            Metering::Off => self.go(&mut executor, program),
            Metering::On(every) => metered(executor, every, |metered| self.go(metered, program)),
        }
    }
}

/// 入力の領域の実行ファイルを、引数の領域の指定 ([`Given`])、添えるファイル ([`sake_beside`](super::saving::sake_beside))、
/// 標準入力の領域と一緒に動かし、ホストとのやり取りを記録する。`translate` と `bench`、入力の台本 ([`sake_script`](super::driven::sake_script)) と
/// 仮想の時計 ([`sake_virtual_clock`](super::driven::sake_virtual_clock)) は [`sake_run`] と同じ。
///
/// # 契約
/// - 後: 記録を記録の領域へ置き、ゲストの終了コードの下位 8 ビット (終了しなかったら 125、ベンチの台本の終わりなら 0) を返す。指定が使えなければ理由を出力の領域へ書いて 2 を返し、記録の領域は空になる @test(a_run_recorded_on_node_replays_and_minimizes_on_both_hosts)
#[unsafe(no_mangle)]
pub extern "C" fn sake_record(translate: u32, step_limit: u64, speakers: u32, code_page: u32, bench: u32) -> u32 {
    TRACE.with(taken);
    said(with_given(|program, given| {
        let options = applied(given, program.exe, options(step_limit, speakers, code_page)?)?;
        let host = Box::new(driven(bench)?);
        let Driven::Recorded(outcome, trace) = Drive::Record { options, host }.run(translate, program)? else { return Err("記録していない".to_owned()) };
        keep_trace(&trace);
        Ok(match &outcome.end {
            End::Halted if bench != 0 => (0, format!("sake: ベンチの台本が終わった ({} 命令)\n", outcome.steps)),
            End::Exited { code, exception } => {
                // 例外で終わっていなければ、書く文は空。
                let note = match exception {
                    Some(exception) => format!("sake: 処理されなかった例外 {exception:x?}\n"),
                    None => String::new(),
                };
                (u32::from(code.to_le_bytes()[0]), note)
            }
            end @ (End::Unsupported(_) | End::BadImage(_) | End::Hung | End::StepLimit | End::Halted | End::Cancelled | End::Broken(_) | End::Limit(_) | End::Host(_)) => (NOT_EXITED, format!("sake: {end:?} ({} 命令)\n", outcome.steps)),
        })
    }))
}

/// 記録の領域の記録を、入力の領域の実行ファイル (添えるものは [`sake_record`] と同じ) で再生する。設定は記録のもの。
/// `translate` は実行器で、`cross` が 0 なら記録と同じ実行器、他なら違う実行器の記録を再生する。
///
/// # 契約
/// - 後: 記録と同じ実行なら 0、違えば 1、記録か指定が使えなければ 2 を返し、どれも一行を出力の領域へ書く @test(a_run_recorded_on_node_replays_and_minimizes_on_both_hosts) @test(a_recorded_run_is_profiled_and_replayed_on_node)
#[unsafe(no_mangle)]
pub extern "C" fn sake_replay(translate: u32, cross: u32) -> u32 {
    said(with_given(|program, _| {
        let recorded = read_recorded()?;
        let Driven::Replayed(replayed) = Drive::Replay { recorded: &recorded, cross: cross != 0 }.run(translate, program)? else { return Err("再生していない".to_owned()) };
        Ok(match replayed {
            Ok(outcome) => (0, format!("sake: 記録と同じ実行 ({:?}、{} 命令、{} のやり取り)\n", outcome.end, outcome.steps, recorded.events.len())),
            Err(error) => (MISMATCH, format!("sake: 記録と違う: {error:?}\n")),
        })
    }))
}

/// 記録の領域の記録を縮める ([`sake_replay`] と同じ指定)。指定の残す出力があればそれを出力に含む、無ければ終わり方が同じ記録を保つ。
///
/// # 契約
/// - 後: 縮めた記録を記録の領域へ置いて 0 を返す。記録を再生できないか保つ条件を満たさなければ 1、記録か指定が使えなければ 2 を返し、記録の領域は空になる。どれも一行を出力の領域へ書く @test(a_run_recorded_on_node_replays_and_minimizes_on_both_hosts)
#[unsafe(no_mangle)]
pub extern "C" fn sake_minimize() -> u32 {
    said(with_given(|program, given| {
        let recorded = read_recorded()?;
        let keep = match given.keep {
            Some("") => return Err("--keep-output の値が空".to_owned()),
            Some(text) => Keep::Output(text.as_bytes().to_vec()),
            None => Keep::End,
        };
        let minimized = recorded.header.options().and_then(|options| sake_windows::trace::minimize(&recorded, &mut Reference, program, options, &keep));
        Ok(match minimized {
            Ok(minimized) => {
                keep_trace(&minimized);
                (0, format!("sake: {} から {} のやり取りへ ({})\n", recorded.events.len(), minimized.events.len(), minimized.end))
            }
            Err(error) => (MISMATCH, format!("sake: 記録を再生できない: {error:?}\n")),
        })
    }))
}

/// 終了コードと文 `said` の文を出力の領域へ書き、終了コードを返す。使えない指定は理由を書いて [`USAGE`]。
fn said(said: Result<(u32, String), Refusal>) -> u32 {
    let (code, text) = match said {
        Ok(said) => said,
        Err(why) => (USAGE, format!("sake: {why}\n")),
    };
    set_output(&text);
    code
}

/// `trace` を記録の領域へ置く。
fn keep_trace(trace: &Trace) {
    TRACE.with(|region| *region.borrow_mut() = text::write(trace).into_bytes());
}

/// 記録の領域の記録を読む (領域は空になる)。
fn read_recorded() -> Result<Trace, Refusal> {
    let bytes = TRACE.with(taken);
    let text = core::str::from_utf8(&bytes).map_err(|_| "記録が UTF-8 でない".to_owned())?;
    text::parse(text).map_err(|error| format!("記録を読めない: {error:?}"))
}

/// [`placed`] の実行するものと指定を `use_it` へ渡す。指定の無い呼び出しは使えない。
fn with_given<R>(use_it: impl FnOnce(Program<'_>, &Given<'_>) -> Result<R, Refusal>) -> Result<R, Refusal> {
    placed(|program, given| use_it(program, given.ok_or_else(|| "指定の語が無い".to_owned())?))
}
