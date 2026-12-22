//! この機械の Linux の上で実行ファイルを動かす道具 (tests/native/main.rs と tests/arm64.rs が使う)。

use std::io::Write as _;
use std::os::unix::fs::MetadataExt as _;
use std::os::unix::process::ExitStatusExt as _;
use std::path::Path;
use std::process::{Command, Stdio};

use sake_linux::stack::Identity;

/// 試験の道具の結果 (失敗は試験が見せる)。
pub(crate) type Tried<T> = Result<T, Box<dyn std::error::Error>>;

/// 終わり方。
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Finish {
    Exited(i32),
    Signaled(i32),
    Other(String),
}

/// 動かした結果。
pub(crate) struct Ended {
    pub(crate) end: Finish,
    pub(crate) out: Vec<u8>,
    pub(crate) err: Vec<u8>,
    /// 動かしたプロセスの識別。
    pub(crate) identity: Identity,
}

/// 機械ごとに違う上限を揃える。記述子の数は Linux の既定の 1024。スタックは Linux の既定で sake の値でもある 8 MiB (GitHub の機械は 16 MiB)。
/// コアの上限 1 は、ファイルにもパイプの先の道具にもコアを渡さない、Linux が決めた値 (core(5))。
pub(crate) const LIMITS: [&str; 3] = ["--stack=8388608:", "--core=1:", "--nofile=1024:"];

/// `program` を、どの機械でも同じ条件 (上限・既定のシグナルの処理・無作為化なし・CPU `cpu` の名乗り) で起動する命令。
/// 無視するシグナルは親から引き継ぐので (後ろで動かしたシェルは SIGINT を無視する)、既定に戻す。
pub(crate) fn fixed(cpu: &str, program: &str) -> Command {
    let mut command = Command::new("/usr/bin/prlimit");
    command.args(LIMITS).args(["/usr/bin/env", "--default-signal", "/usr/bin/setarch", cpu, "-R", program]);
    command
}

/// 使う人とグループ `owner` で走る命令 `command` を、環境 `environment`、標準入力 `input` で終わりまで動かす。
pub(crate) fn watch(mut command: Command, owner: (u32, u32), environment: &[(&str, &str)], input: &[u8]) -> Tried<Ended> {
    let mut child = command
        .env_clear()
        .envs(environment.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let identity = Identity { user: owner.0, group: owner.1, process: child.id(), parent: std::process::id() };
    let mut stdin = child.stdin.take().ok_or("標準入力が無い")?;
    let output = std::thread::scope(|scope| {
        // 読まずに終わるゲストもあるので、書けなくてもよい。
        scope.spawn(move || drop(stdin.write_all(input)));
        child.wait_with_output()
    })?;
    let end = match (output.status.code(), output.status.signal()) {
        (Some(code), _) => Finish::Exited(code),
        (None, Some(signal)) => Finish::Signaled(signal),
        (None, None) => Finish::Other(output.status.to_string()),
    };
    Ok(Ended { end, out: output.stdout, err: output.stderr, identity })
}

/// `program` を、引数 `arguments`、環境 `environment`、標準入力 `input` で終わりまで動かす。
pub(crate) fn ended(cpu: &str, program: &str, arguments: &[&str], environment: &[(&str, &str)], input: &[u8]) -> Tried<Ended> {
    let mut command = fixed(cpu, program);
    command.args(arguments);
    let own = std::fs::metadata("/proc/self")?;
    watch(command, (own.uid(), own.gid()), environment, input)
}

/// guest/linux/<名前>.rs を、musl と標準ライブラリを静的に結合した `target` の実行ファイルにして `path` へ置き、その中身を返す。
pub(crate) fn compile(target: &str, name: &str, path: &Path) -> Tried<Vec<u8>> {
    let source = format!("{}/../../guest/linux/{name}.rs", env!("CARGO_MANIFEST_DIR"));
    let built = Command::new("rustc")
        .args(["--edition=2024", "-Copt-level=2", "-Clinker=rust-lld", "-Ctarget-feature=+crt-static", "-Crelocation-model=static", "--target", target, "-o"])
        .arg(path)
        .arg(source)
        .output()?;
    if !built.status.success() {
        return Err(String::from_utf8_lossy(&built.stderr).into());
    }
    Ok(std::fs::read(path)?)
}
