//! ゲストのビルドに使う LLVM を用意する。GitHub Actions と開発者の機械で同じ版を使う。

use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{self, Command};

const VERSION: &str = "23.1.7";
const TAG: &str = "20261202";
const RELEASES: &str = "https://github.com/mstorsjo/llvm-mingw/releases/download";
const USAGE: &str = "使い方: sake-llvm <置き場所> [--github]\nLLVM を用意し、SAKE_LLVM_BIN に設定するパスを標準出力に書く。";

/// 配布元の release に記載の SHA-256。ホストの種類で選ぶ。同じ配布物で各 OS のゲストを作れる。
fn package(os: &str, arch: &str) -> io::Result<(&'static str, &'static str)> {
    match (os, arch) {
        ("linux", "x86_64") => Ok(("ubuntu-22.04-x86_64", "a6e2251b0e80035795726afe6b8f5be7c095826ff28434188ce18c4b82f0802b")),
        ("linux", "aarch64") => Ok(("ubuntu-22.04-aarch64", "b2cf20bc5e8ca2a1c9a15b4d060ab8de51cde47df4c98dd3eb4e7fab755bf4b7")),
        ("windows", "x86_64") => Ok(("x86_64", "89853ceeae5863c9e69b13576d0da910b586aff5b250a3a4c2951cd71b497158")),
        ("macos", "x86_64" | "aarch64") => Ok(("macos-universal", "cbf33e0d169989c45f250c01e22f6db85471def1c53474a9b408419de2f2e4fa")),
        _ => Err(io::Error::other(format!("LLVM の配布物の無い機械: {os} {arch}"))),
    }
}

fn run(command: &mut Command) -> io::Result<String> {
    let output = command.output().map_err(|error| io::Error::other(format!("{command:?}: {error}")))?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        return Err(io::Error::other(format!("{command:?}: {} {reason}", output.status)));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn verify(archive: &Path, digest: &str) -> io::Result<()> {
    let verified = if cfg!(windows) {
        let output = run(Command::new("certutil.exe").arg("-hashfile").arg(archive).arg("SHA256"))?;
        output.lines().any(|line| line.trim().eq_ignore_ascii_case(digest))
    } else {
        let mut sum = if cfg!(target_os = "macos") {
            let mut command = Command::new("shasum");
            command.args(["-a", "256"]);
            command
        } else {
            Command::new("sha256sum")
        };
        let output = run(sum.stdin(fs::File::open(archive)?))?;
        output.split_ascii_whitespace().next() == Some(digest)
    };
    if !verified {
        return Err(io::Error::other(format!("{} の SHA-256 が {digest} と違う", archive.display())));
    }
    Ok(())
}

/// lld は起動した名前で形式を選ぶ。Unix の配布物には Mach-O 用の名前が無く、Windows には ld.lld.exe だけがある。
fn linkers(bin: &Path) -> io::Result<()> {
    #[cfg(unix)]
    std::os::unix::fs::symlink("lld", bin.join("ld64.lld"))?;
    #[cfg(windows)]
    for name in ["ld64.lld.exe", "lld-link.exe"] {
        fs::copy(bin.join("ld.lld.exe"), bin.join(name))?;
    }
    Ok(())
}

fn check(bin: &Path) -> io::Result<()> {
    for name in ["clang", "ld.lld", "lld-link", "ld64.lld", "llvm-dlltool", "llvm-rc"] {
        let tool = bin.join(format!("{name}{}", env::consts::EXE_SUFFIX));
        if !tool.is_file() {
            return Err(io::Error::other(format!("{} が無い", tool.display())));
        }
        // llvm-rc と llvm-dlltool は --version を受け取らない。
        if matches!(name, "clang" | "ld.lld" | "lld-link" | "ld64.lld") {
            let version = run(Command::new(&tool).arg("--version"))?;
            if !version.split_ascii_whitespace().any(|word| word == VERSION) {
                return Err(io::Error::other(format!("{} が LLVM {VERSION} でない: {version}", tool.display())));
            }
        }
    }
    Ok(())
}

/// 作業用の場所に取り寄せて開き、道具が揃ったものだけを最後に移す。
fn prepare(work: &Path, name: &str, digest: &str, dest: &Path) -> io::Result<()> {
    let extension = if cfg!(windows) { "zip" } else { "tar.xz" };
    let archive = format!("{name}.{extension}");
    let url = format!("{RELEASES}/{TAG}/{archive}");
    eprintln!("LLVM {VERSION} を取得中 {url}");
    let file = work.join(archive);
    run(Command::new("curl")
        .args(["--fail", "--silent", "--show-error", "--location", "--retry", "2", "--max-time", "180", "--proto", "=https", "--output"])
        .arg(&file).arg(url))?;
    verify(&file, digest)?;
    // Windows の ZIP には、Git Bash の GNU tar ではなく OS 同梱の bsdtar を使う。
    let tar = if cfg!(windows) {
        let system = env::var_os("SystemRoot").ok_or_else(|| io::Error::other("SystemRoot が無い"))?;
        PathBuf::from(system).join("System32/tar.exe")
    } else {
        PathBuf::from("tar")
    };
    run(Command::new(tar).arg("-xf").arg(&file).current_dir(work))?;
    let unpacked = work.join(name);
    linkers(&unpacked.join("bin"))?;
    check(&unpacked.join("bin"))?;
    fs::write(unpacked.join(".sake-sha256"), digest)?;
    fs::rename(unpacked, dest)
}

fn install(root: &Path) -> io::Result<PathBuf> {
    let (platform, digest) = package(env::consts::OS, env::consts::ARCH)?;
    let name = format!("llvm-mingw-{TAG}-ucrt-{platform}");
    let dest = root.join(&name);
    let bin = dest.join("bin");
    if dest.exists() {
        if fs::read_to_string(dest.join(".sake-sha256"))? != digest {
            return Err(io::Error::other(format!("{} に別の配布物がある", dest.display())));
        }
        check(&bin)?;
    } else {
        fs::create_dir_all(root)?;
        let work = root.join(format!(".sake-llvm-{}", process::id()));
        fs::create_dir(&work)?;
        let result = prepare(&work, &name, digest, &dest);
        let cleanup = fs::remove_dir_all(&work);
        result?;
        cleanup?;
    }
    Ok(bin)
}

fn append(variable: &str, line: &str) -> io::Result<()> {
    let path = env::var_os(variable).ok_or_else(|| io::Error::other(format!("{variable} が無い")))?;
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{line}")
}

fn main() -> io::Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.is_empty() || matches!(args.as_slice(), [flag] if flag == "--help") {
        println!("{USAGE}");
        return Ok(());
    }
    let (root, github) = match args.as_slice() {
        [root] if root != "--github" => (root, false),
        [root, flag] if flag == "--github" => (root, true),
        _ => return Err(io::Error::other(USAGE)),
    };
    let root = std::path::absolute(root)?;
    let bin = install(&root)?;
    let path = bin.to_str().filter(|path| !path.contains(['\n', '\r'])).ok_or_else(|| io::Error::other("パスを一行で表せない"))?;
    if github {
        append("GITHUB_ENV", &format!("SAKE_LLVM_BIN={path}"))?;
        append("GITHUB_PATH", path)?;
    }
    println!("{path}");
    Ok(())
}

#[cfg(test)]
mod tests;
