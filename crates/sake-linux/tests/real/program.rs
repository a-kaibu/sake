//! 実行ファイルを、この機械の Linux でどの機械でも同じ条件で動かす道具と、普通のコマンドの作り方 (tests/native/main.rs と tests/arm64.rs が使う)。

use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::Command;

use sake_harness::Scratch;

use crate::real::{Ended, LIMITS, Tried, watch};

/// `program` を、どの機械でも同じ条件 (上限・既定のシグナルの処理・無作為化なし・CPU `cpu` の名乗り) で起動する命令。
/// 無視するシグナルは親から引き継ぐので (後ろで動かしたシェルは SIGINT を無視する)、既定に戻す。
pub(crate) fn fixed(cpu: &str, program: &str) -> Command {
    let mut command = Command::new("/usr/bin/prlimit");
    command.args(LIMITS).args(["/usr/bin/env", "--default-signal", "/usr/bin/setarch", cpu, "-R", program]);
    command
}

/// `nobody` の使う人とグループの番号。
const NOBODY: u32 = 65534;

/// `program` を、引数 `arguments`、環境 `environment`、標準入力 `input` で終わりまで動かす。
pub(crate) fn ended(cpu: &str, program: &str, arguments: &[&str], environment: &[(&str, &str)], input: &[u8]) -> Tried<Ended> {
    let mut command = fixed(cpu, program);
    command.args(arguments);
    let own = std::fs::metadata("/proc/self")?;
    // sake の始めのプロセスは root でない。試験を root で動かすときも、本物は同じ立場 (nobody) で動かして比べる。
    let owner = if own.uid() == 0 { (NOBODY, NOBODY) } else { (own.uid(), own.gid()) };
    // ゲストの作るファイルは、動かす使う人の書ける使い捨ての所に置く。
    let scratch = Scratch::new("linux-run")?;
    std::fs::set_permissions(scratch.path(), std::fs::Permissions::from_mode(0o777))?;
    command.current_dir(scratch.path()).uid(owner.0).gid(owner.1);
    watch(command, owner, environment, input)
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
