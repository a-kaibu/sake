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
//!   答えてクリックする ([`sake_drive::bench`]、masu のベンチの台本と同じ手順)。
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
//! - `sake mac [--steps <上限>] [--mount <ゲストの名前>=<ホストの名前>]… <実行ファイル> [引数…]`: Mac のコマンドを実行する ([`mac`])。
//! - `sake pipe <Linux の実行ファイル> [引数…] -- <Mac の実行ファイル> [引数…]`: 一つのカーネルでパイプにつなぐ ([`pipe`])。
//! - `sake prof …`: プロファイラー ([`sake_prof::command`]、docs/profiler.md)。
//!
//! 大域のアロケータは確保を数える [`sake_prof::alloc::Counting`]: `sake prof` の記録の確保の数は
//! それを読む。どのコマンドも同じ一つの実行ファイルなので、測る実行と測らない実行の機械語は同じ。

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (読む crate と読まない
// crate が混じると、Option などの篩型の形が crate ごとに食い違い、Flux が内部の誤りで止まる)。
#[cfg(flux)]
extern crate flux_core;

mod agent;
mod args;
mod input;
mod linux;
mod mac;
mod mount;
mod net;
mod pipe;
mod program;
mod screen;

use crate::args::{Command, Exe, HELP, parse};
use crate::program::{read, read_trace, with_compat, with_program, write};
use std::path::PathBuf;
use std::process::ExitCode;

use sake::end::End;
use sake_host_native::NativeHost;
use sake::run::{FontList, Options, Outcome, PopupMenus, Reference};
use sake_windows::run_networked;
use sake_trace::text;

#[global_allocator]
static ALLOCATOR: sake_prof::alloc::Counting = sake_prof::alloc::Counting;

/// ゲストの終了以外で終わったときの終了コード。
const NOT_EXITED: u8 = 125;
/// 引数の誤り。
const USAGE: u8 = 2;
/// 再生が記録と違った。
const MISMATCH: u8 = 1;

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

/// run は実行して終わり方の終了コード、record は記録も書く。replay と minimize は記録と同じなら成功、違えば MISMATCH。
fn execute(command: Command) -> Result<ExitCode, ExitCode> {
    match command {
        Command::Run { exe, root, steps, speakers, code_page, screen, popup_menus, opengl, compat, record, bench } => with_program(&exe, |program| {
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
            options.opengl = opengl;
            if let Some(path) = compat {
                options = with_compat(&path, program.exe, options)?;
            }
            let outcome = match record {
                None => {
                    let mut host = host;
                    let mut outside = net::Outside::new(net::operating_system, net::operating_system_names);
                    run_networked(&mut host, &mut Reference, program, options, (net::source_address(), &mut outside))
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
            screen::linux(&exe, &mounts)
        }
        Command::Agent { exe, root, code_page, screen, mounts } if agent::mac::is_macho(&exe.path) => {
            if root.is_some() || code_page.is_some() || screen.is_some() || exe.fonts.is_some() || exe.stdin.is_some() || exe.font_list == FontList::Measured {
                eprintln!("sake: Mac の実行ファイルの agent の選択肢は --mount だけ (引数は -- の後に書く)");
                return Err(ExitCode::from(USAGE));
            }
            screen::mac(&exe, &mounts)
        }
        Command::Agent { mounts, .. } if !mounts.is_empty() => {
            eprintln!("sake: --mount は Linux と Mac の実行ファイルだけで使う");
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

/// 最初の引数が `linux`・`mac`・`prof` なら残りの引数でそのコマンドを実行した終了コード。他は、引数を読めなければ使い方を標準エラーへ書いて使い方の誤り。読めればコマンドを実行した終了コード。
fn main() -> ExitCode {
    // 読めない引数は使い方の誤りにする。
    let args = match sake_prof::args::utf8() {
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
