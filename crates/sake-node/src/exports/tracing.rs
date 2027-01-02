//! 実行の記録・再生・縮小。ネイティブの `sake record`・`sake replay`・`sake minimize` と同じく参照実行器で動かし、同じ記録を読み書きする。
//!
//! どの関数も、そのコマンドの終了コードを返し、標準エラーに書く文を出力の領域へ置く。

use sake::compat::Profile as Compat;
use sake::run::{Arguments, FontList, OpenGl, PopupMenus, Screen, Stdin, join_arguments};
use sake_node_core::given::Given;
use sake_trace::{Keep, Trace, text};

use super::unix::fresh;
use super::*;

/// 記録と違う (`sake replay` と `sake minimize`)。
const MISMATCH: u32 = 1;
/// 指定か記録が使えない。
const USAGE: u32 = 2;
/// 実行が終了コードを持たずに終わった。
const NOT_EXITED: u32 = 125;

/// 使えない指定の理由。
type Refusal = String;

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

/// 入力の領域の実行ファイルを、引数の領域の指定 ([`Given`])、添えるファイル ([`sake_beside`](super::saving::sake_beside))、
/// 標準入力の領域と一緒に参照実行器で動かし、ホストとのやり取りを記録する。`bench` は [`sake_run`] と同じ。
///
/// # 契約
/// - 後: 記録を記録の領域へ置き、ゲストの終了コードの下位 8 ビット (終了しなかったら 125、ベンチの台本の終わりなら 0) を返す。指定が使えなければ理由を出力の領域へ書いて 2 を返し、記録の領域は空になる @test(a_run_recorded_on_node_replays_and_minimizes_on_both_hosts)
#[unsafe(no_mangle)]
pub extern "C" fn sake_record(step_limit: u64, speakers: u32, code_page: u32, bench: u32) -> u32 {
    TRACE.with(taken);
    said(with_program(|program, given| {
        let options = recorded_options(given, program.exe, options(step_limit, speakers, code_page)?)?;
        let host = if bench != 0 { JsHost::with_bench() } else { JsHost::default() };
        let (outcome, trace, _) = sake_windows::trace::record(host, &mut Reference, program, options);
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
///
/// # 契約
/// - 後: 記録と同じ実行なら 0、違えば 1、記録か指定が使えなければ 2 を返し、どれも一行を出力の領域へ書く @test(a_run_recorded_on_node_replays_and_minimizes_on_both_hosts)
#[unsafe(no_mangle)]
pub extern "C" fn sake_replay() -> u32 {
    said(with_program(|program, _| {
        let recorded = read_recorded()?;
        let replayed = recorded.header.options().and_then(|options| sake_windows::trace::replay(&recorded, &mut Reference, program, options));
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
    said(with_program(|program, given| {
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

/// 置かれた実行ファイル・指定・添えるファイル・標準入力から実行するものを組み、`use_it` へ渡す。置かれた領域は空になる。
fn with_program<R>(use_it: impl FnOnce(Program<'_>, &Given<'_>) -> Result<R, Refusal>) -> Result<R, Refusal> {
    let exe = INPUT.with(taken);
    let words = ARGUMENTS.with(taken);
    let stdin = STANDARD_INPUT.with(taken);
    let beside = BESIDE.with(|beside| core::mem::take(&mut *beside.borrow_mut()));
    let given = Given::read(&words).ok_or_else(|| "指定の語が使えない".to_owned())?;
    let name = ExeName::new(given.name).ok_or_else(|| format!("{}: 実行ファイルの名前は空でなく、制御文字と \\ / : * ? \" < > | を含まない", given.name))?;
    let (mut libraries, mut fonts) = (Vec::new(), Vec::new());
    for file in &beside {
        let (name, bytes) = file.parts().ok_or_else(|| "添えるファイルの名前が UTF-8 でない".to_owned())?;
        if file.is_font() {
            fonts.push(MachineFont { name, bytes });
        } else {
            libraries.push(Library { name, bytes: bytes.into() });
        }
    }
    let arguments: Vec<String> = given.arguments.iter().map(|&argument| argument.to_owned()).collect();
    let line = join_arguments(&arguments);
    let arguments = Arguments::new(&line).ok_or_else(|| "引数に制御文字がある".to_owned())?;
    let font_list = match given.font_list {
        "supplied" => FontList::Supplied,
        "measured" => FontList::Measured,
        other => return Err(format!("書体の一覧 {other}")),
    };
    let stdin = match given.stdin {
        "nul" => Stdin::Nul,
        "pipe" => Stdin::Pipe(&stdin),
        other => return Err(format!("標準入力 {other}")),
    };
    let program = Program::exe(&exe).with_libraries(&libraries).with_fonts(&fonts).named(name).listing(font_list).with_arguments(arguments).with_stdin(stdin);
    use_it(program, &given)
}

/// 記録する実行の設定: `base` に指定の画面・ポップアップメニュー・OpenGL・互換設定を当てる。
fn recorded_options(given: &Given<'_>, exe: &[u8], base: Options) -> Result<Options, Refusal> {
    let mut options = base;
    if let Some(screen) = given.screen {
        options.screen = Screen::from_name(screen).ok_or_else(|| format!("--screen の値 {screen}"))?;
    }
    options.popup_menus = match given.popup_menus {
        "unsupported" => PopupMenus::Unsupported,
        "undrawn" => PopupMenus::Undrawn,
        other => return Err(format!("ポップアップメニュー {other}")),
    };
    options.opengl = match given.opengl {
        "generic" => OpenGl::Generic,
        "driver" => OpenGl::Driver,
        other => return Err(format!("OpenGL {other}")),
    };
    let Some(compat) = given.compat else { return Ok(options) };
    let compat = Compat::parse(compat).map_err(|error| format!("互換設定の {} 行目: {}", error.line, error.reason))?;
    compat.apply(exe, options).map_err(|_| "実行ファイルが互換設定の対象 (sha256) と違う".to_owned())
}
