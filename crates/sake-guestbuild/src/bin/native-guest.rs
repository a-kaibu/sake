//! CI の Windows のジョブ (scripts/ci/windows.sh) が、確かめるゲストだけを作って実機で動かす道具。リポジトリの頂で動かす。
//!
//! - `native-guest --list <ディレクトリ> <名前>...`: そのゲスト (`ALL` は全て) を確かめるために動かすゲストを作って `<ディレクトリ>` へ書き、その表を
//!   標準出力へ書く。`--near` は、前に動かすゲストを初めに入力を送る二つだけにし、`--only` は前に何も動かさない。
//! - `native-guest --first <ディレクトリ>`: 初めに入力を送る二つのゲストだけを作り、同じ表を書く。
//! - `native-guest --run <名前> <実行ファイル> <標準出力のファイル> <標準エラーのファイル>`: その名前のゲストの引数と標準入力を渡して、実行ファイルのディレクトリで動かし、終了コードを 32 ビットの
//!   符号なしの十進で標準出力へ書く (bash の `$?` は下位 8 ビットしか持たず、処理されなかった例外の番号 STATUS_* を比べられない)。
//!
//! sake-testkit の `sake-guest` は全てのゲストを作ってから自分に埋め込むので、一つを確かめるだけで 30〜50 秒かかった。

use std::fs::{self, File};
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, ExitCode, ExitStatus, Stdio};

use sake_guestbuild::each;
use sake_guestbuild::guests::{self, Guest};
use sake_guestbuild::native::{Before, Candidate, FIRST_INPUTS, native_run, needed, uses_the_desktop};

/// ゲストの源。
const SOURCES: &str = "guest";
/// 作る途中のものの置き場。次の run へ引き継ぎ、変わらないものは作り直さない。
const BUILT: &str = "target/guest-build";
/// ゲストが読む DLL とデータ。
const BESIDE: [(&str, &str); 4] = [(BUILT, "dllbase.dll"), (BUILT, "capture_owner_image.dll"), (BUILT, "dllmod.dll"), (SOURCES, "data.txt")];

const USAGE: &str = "使い方: native-guest --list <ディレクトリ> ALL | (--list | --near | --only) <ディレクトリ> <名前>... | native-guest --first <ディレクトリ> | native-guest --run <名前> <実行ファイル> <標準出力のファイル> <標準エラーのファイル>";

/// `from/<name>` を `dir` へ写す。
fn put(from: &str, name: &str, dir: &Path) -> Result<(), String> {
    let from = Path::new(from).join(name);
    fs::copy(&from, dir.join(name)).map(drop).map_err(|error| format!("{}: {error}", from.display()))
}

/// `chosen` を確かめるために動かすゲストを作って `dir` へ書き、一行ずつの表にする: 名前、実行ファイルの名前、終了コード、
/// sake (実ホスト) の ANSI コードページ、標準エラーを比べるか (`stderr` か `-`)、sake (実ホスト) も動かして比べるか (`sake` か、実機で
/// 測った表だけのゲストは `-`)、コマンド行の引数 (0x1F で区切る。無ければ `-`)。標準入力の中身があれば `<名前>.stdin` にも書く。
fn list(dir: &Path, chosen: &[&str], before: Before) -> Result<String, String> {
    let (sources, built) = (Path::new(SOURCES), Path::new(BUILT));
    for place in [dir, built] {
        fs::create_dir_all(place).map_err(|error| format!("{}: {error}", place.display()))?;
    }
    let measured: Vec<Guest> = guests::read(sources)?.into_iter().filter(|guest| guest.golden).collect();
    let names: Vec<&str> = measured.iter().map(|guest| guest.name.as_str()).collect();
    let chosen = if chosen == ["ALL"] { names.as_slice() } else { chosen };
    if let Some(unknown) = chosen.iter().find(|name| !names.contains(name)) {
        return Err(format!("{SOURCES}/guests.toml に実機と比べるゲスト {unknown} が無い"));
    }
    let wanted = needed(&names, chosen, before);
    let wanted: Vec<&Guest> = measured.iter().filter(|guest| wanted.contains(&guest.name.as_str())).collect();
    let libs = guests::libraries(sources, built)?;
    each(&wanted, |guest| guests::executable(sources, built, &libs, guest).map(drop))?;
    let mut candidates = Vec::new();
    for guest in &wanted {
        let exe = built.join(format!("{}.exe", guest.name));
        let bytes = fs::read(&exe).map_err(|error| format!("{}: {error}", exe.display()))?;
        candidates.push(Candidate { name: &guest.name, desktop: uses_the_desktop(&bytes) });
    }
    let run = native_run(&candidates, chosen, before);
    for (from, name) in BESIDE {
        put(from, name, dir)?;
    }
    let mut table = String::new();
    for guest in wanted.iter().filter(|guest| run.contains(&guest.name.as_str())) {
        put(BUILT, &format!("{}.exe", guest.name), dir)?;
        let stderr = if guest.stderr { "stderr" } else { "-" };
        let sake = if guest.measured_only { "-" } else { "sake" };
        let arguments = if guest.arguments.is_empty() { "-".to_owned() } else { guest.arguments.join("\u{1f}") };
        if let Some(text) = &guest.stdin {
            let path = dir.join(format!("{}.stdin", guest.name));
            fs::write(&path, text).map_err(|error| format!("{}: {error}", path.display()))?;
        }
        table.push_str(&format!("{}\t{}\t{}\t{}\t{stderr}\t{sake}\t{arguments}\n", guest.name, guest.file_name(), guest.exit_code(), guest.codepage));
    }
    Ok(table)
}

/// 読み書きできる NUL の装置。
///
/// 標準入力の記録 (guest/nuldevice.golden の null.write など) は、読み書きできる NUL で取った。`Stdio::null()` とシェルの `< /dev/null`
/// は読むだけの NUL を渡し、書くと ERROR_ACCESS_DENIED になるので、この道具が自分で開く。
fn null_device() -> std::io::Result<File> {
    File::options().read(true).write(true).open("NUL")
}

/// `command` を、標準入力に `stdin` を書き終えて閉じたパイプ (無ければ [`null_device`]) を渡して動かす。
fn fed(command: &mut Command, stdin: Option<&str>) -> std::io::Result<ExitStatus> {
    let Some(text) = stdin else { return command.stdin(null_device()?).status() };
    let mut child = command.stdin(Stdio::piped()).spawn()?;
    if let Some(mut pipe) = child.stdin.take() {
        pipe.write_all(text.as_bytes())?;
    }
    child.wait()
}

/// ゲスト `name` の実行ファイル `exe` を動かした終了コード。
fn run(name: &str, exe: &str, stdout: &str, stderr: &str) -> Result<u32, String> {
    let list = guests::read(Path::new(SOURCES))?;
    let guest = list.iter().find(|guest| guest.name == name).ok_or_else(|| format!("{SOURCES}/guests.toml に {name} が無い"))?;
    let create = |path: &str| File::create(path).map_err(|error| format!("{path}: {error}"));
    let (stdout, stderr) = (create(stdout)?, create(stderr)?);
    let exe = std::path::absolute(exe).map_err(|error| format!("{exe}: {error}"))?;
    let mut command = Command::new(&exe);
    if let Some(dir) = exe.parent() {
        command.current_dir(dir);
    }
    let status = fed(command.args(&guest.arguments).stdout(stdout).stderr(stderr), guest.stdin.as_deref()).map_err(|error| format!("{}: 動かせない: {error}", exe.display()))?;
    status.code().map(|code| u32::from_ne_bytes(code.to_ne_bytes())).ok_or_else(|| format!("{}: 終了コードが無い ({status})", exe.display()))
}

/// 引数の求めた文。
fn answer(args: &[&str]) -> Result<String, String> {
    if let ["--run", name, exe, stdout, stderr] = args {
        return run(name, exe, stdout, stderr).map(|code| format!("{code}\n"));
    }
    if let ["--first", dir] = args {
        return list(Path::new(dir), &FIRST_INPUTS, Before::Nothing);
    }
    let before = match args.first() {
        Some(&"--list") => Before::All,
        Some(&"--near") => Before::Input,
        Some(&"--only") => Before::Nothing,
        _ => return Err(USAGE.to_owned()),
    };
    list(Path::new(args.get(1).ok_or(USAGE)?), args.get(2..).unwrap_or_default(), before)
}

fn main() -> ExitCode {
    let Ok(args) = std::env::args_os().skip(1).map(std::ffi::OsString::into_string).collect::<Result<Vec<_>, _>>() else {
        eprintln!("native-guest: 引数が UTF-8 でない");
        return ExitCode::from(2);
    };
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let answer = answer(&args);
    match answer {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("native-guest: {why}");
            ExitCode::from(2)
        }
    }
}
