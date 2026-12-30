//! 確かめるゲストだけを作って動かし、出力・標準エラー・終了コードを Windows 実機の記録 (guest/<名前>.golden) と比べる道具。
//! リポジトリの頂で動かす。
//!
//! - `native-guest windows [windows-2025] [--part] ALL|<名前>...`: この Windows で動かす。`windows-2025` は CI の仮想機で、測った違い
//!   (guest/windows-2025) を当てた記録と比べる。`--part` は全件を分けた一組で、全件と同じく最初の照合で違えば失敗にする。
//! - `native-guest sake ALL|<名前>...`: sake の実ホスト (target/release/sake) で動かす。いつも元の記録と比べる。
//! - `native-guest guest <ディレクトリ> <名前>`: 作ってあるゲストを一つ動かし、出力をファイルに残す。[`Starter`] が起こす。
//!
//! sake-testkit の `sake-guest` は全てのゲストを作ってから自分に埋め込むので、一つを確かめるだけで 30〜50 秒かかった。

use std::fs::{self, File};
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, ChildStdout, Command, ExitCode, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use sake_guestbuild::{apart, each};
use sake_guestbuild::guests::{self, Guest, Libraries};
use sake_guestbuild::native::{Before, Candidate, FIRST_INPUTS, Ime, initial_input, native_run, needed, recheck_set, uses_the_desktop};
#[path = "native-guest/check.rs"]
mod check;
#[path = "native-guest/launch.rs"]
mod launch;
use sake_guestbuild::tool::{self, at};
#[path = "native-guest/sake.rs"]
mod sake;
use sake::{run, output, placed, changes, stdout_matches, sake};
#[path = "native-guest/workshop.rs"]
mod workshop;
use workshop::{Workshop, code_file};
#[path = "native-guest/windows.rs"]
mod windows;
use windows::windows;

/// Microsoft Store の OpenGL の互換パックの番号。
const COMPATIBILITY_PACK: &str = "9NQPSL29BFFF";
/// ゲストの源。
const SOURCES: &str = "guest";
/// 作る途中のものの置き場。次の run へ引き継ぎ、変わらないものは作り直さない。
const BUILT: &str = "target/guest-build";
/// ゲストを動かすディレクトリ。
const PLACE: &str = "target/guest";
/// 初めに入力を送る二つのゲストを、選んだゲストを作る間に動かすディレクトリ。
const FIRST_PLACE: &str = "target/first-inputs";
/// 出力のファイルの置き場。
const OUTPUTS: &str = "target";
/// ゲストが読む DLL とデータ。
const BESIDE: [(&str, &str); 4] = [(BUILT, "dllbase.dll"), (BUILT, "capture_owner_image.dll"), (BUILT, "dllmod.dll"), (SOURCES, "data.txt")];
/// 一つのゲストを動かす時間の上限。
const LIMIT: Duration = Duration::from_secs(120);
/// sake で並べて動かす組の数。
const WORKERS: usize = 4;
/// 既定の時計の割り込みの間隔 (100 ナノ秒の単位)。
const DEFAULT_TIMER: u32 = 156_250;
/// 時計が落ち着いたと見るまでに、既定の間隔が続く回数 (0.1 秒ごと) と、待つ回数の上限。
const STEADY: usize = 10;
const TIMER_POLLS: usize = 900;

const USAGE: &str = "使い方: native-guest windows [windows-2025] [--part] ALL|<名前>... | native-guest sake ALL|<名前>... | native-guest guest <ディレクトリ> <名前>";

/// `from/<name>` を `dir` へ `to` の名前で写す。
fn put(from: &str, name: &str, dir: &Path, to: &str) -> Result<(), String> {
    let from = Path::new(from).join(name);
    fs::copy(&from, dir.join(to)).map(drop).map_err(at(&from))
}

/// 動かした一つのゲスト。
struct Ran {
    /// 終了コード。時間切れなら `None`。
    code: Option<u32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// 動かした所。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Machine {
    Windows,
    /// CI の仮想機。
    Windows2025,
    Sake,
}

impl Machine {
    const fn name(self) -> &'static str {
        match self {
            Self::Windows | Self::Windows2025 => "Windows 実機",
            Self::Sake => "sake (実ホスト)",
        }
    }
}

/// 記録と違えば、その差を出して `false`。
fn check(machine: Machine, guest: &Guest, ran: &Ran) -> Result<bool, String> {
    let (who, name) = (machine.name(), &guest.name);
    let read = |kind: &str| {
        let path = Path::new(SOURCES).join(format!("{name}.{kind}"));
        fs::read(&path).map_err(at(&path))
    };
    let golden = read("golden")?;
    let mut wrong = String::new();
    if !stdout_matches(machine, guest, &golden, &ran.stdout)? {
        check::stdout_wrong(&mut wrong, guest, &golden, changes(machine, guest)?.as_deref(), ran)?;
    }
    if guest.stderr {
        check::stderr_wrong(&mut wrong, &read("stderr")?, &ran.stderr);
    }
    check::exit_wrong(&mut wrong, machine, guest.exit_code(), ran.code);
    if wrong.is_empty() {
        println!("ok        {who} {name}");
    } else {
        eprintln!("{who} の {name} が記録と違う\n{wrong}");
    }
    Ok(wrong.is_empty())
}

/// 引数の求めた照合の結果。
fn answer(args: &[&str]) -> Result<bool, String> {
    match args {
        ["windows", "windows-2025", names @ ..] => windows(Machine::Windows2025, names),
        ["windows", names @ ..] => windows(Machine::Windows, names),
        ["sake", names @ ..] => sake(names),
        ["guest", dir, name] => launch::guest(dir, name),
        ["prepared", dir, name] => launch::prepared(dir, name),
        _ => Err(USAGE.to_owned()),
    }
}

fn main() -> ExitCode {
    tool::main("native-guest", answer)
}
