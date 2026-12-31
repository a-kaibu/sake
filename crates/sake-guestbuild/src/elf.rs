//! Linux の実行ファイルを作る。

use super::*;

/// Linux の実行ファイルの、スタックの実行の印 (PT_GNU_STACK)。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StackMark {
    /// スタックは実行できない。
    Data,
    /// 印が無い (古い道具で作った実行ファイルの形。読めるページは全て実行できる)。
    Absent,
}

/// Linux のゲストの CPU。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinuxCpu {
    /// i386。
    I386,
    /// Arm64。
    Arm64,
    /// x86-64。
    X64,
}

/// `dir/<名前>.c` を、静的に結合した Linux の実行ファイル `exe` にする。C のランタイムを使わない。
///
/// # Errors
///
/// clang か ld.lld が失敗した。
pub fn linux_exe(cpu: LinuxCpu, dir: &Path, name: &str, mark: StackMark, exe: &Path) -> Result<(), String> {
    let mark = match mark {
        StackMark::Data => "noexecstack",
        StackMark::Absent => "nognustack",
    };
    linux_link(cpu, dir, name, "-fno-pic", &["-static", "-z", mark], exe)
}

/// 番地の決まっていない Linux の実行ファイルの、動的リンカ。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Interpreter<'a> {
    /// PT_INTERP を置かない。
    Absent,
    /// PT_INTERP に名前を置く。
    Named(&'a str),
}

/// `dir/<名前>.c` を、番地の決まっていない (ET_DYN) Linux の実行ファイル `exe` にする。C のランタイムを使わない。
///
/// # Errors
///
/// clang か ld.lld が失敗した。
pub fn linux_relative(cpu: LinuxCpu, dir: &Path, name: &str, interpreter: Interpreter<'_>, exe: &Path) -> Result<(), String> {
    let interpreter = match interpreter {
        Interpreter::Absent => "--no-dynamic-linker".to_owned(),
        Interpreter::Named(path) => format!("--dynamic-linker={path}"),
    };
    linux_link(cpu, dir, name, "-fpie", &["-pie", &interpreter, "-z", "noexecstack"], exe)
}

/// `dir/<名前>.c` を、番地の扱い `code` で翻訳し、`link` で結合して `exe` にする。
fn linux_link(cpu: LinuxCpu, dir: &Path, name: &str, code: &str, link: &[&str], exe: &Path) -> Result<(), String> {
    let obj = exe.with_extension("o");
    let (target, emulation): (&[&str], _) = match cpu {
        LinuxCpu::I386 => (&["--target=i386-linux-gnu", "-march=i686", "-mno-sse"], "elf_i386"),
        LinuxCpu::Arm64 => (&["--target=aarch64-linux-gnu"], "aarch64linux"),
        LinuxCpu::X64 => (&["--target=x86_64-linux-gnu"], "elf_x86_64"),
    };
    run(Command::new(tool("clang"))
        .args(target)
        .args(["-Os", "-ffreestanding", "-fno-builtin", "-fno-stack-protector", code, "-fomit-frame-pointer", "-fno-asynchronous-unwind-tables", "-Wall", "-Wextra", "-Werror", "-c"])
        .arg(dir.join(format!("{name}.c")))
        .arg("-o")
        .arg(&obj))?;
    run(Command::new(tool("ld.lld")).args(["-m", emulation, "--build-id=none"]).args(link).arg("-o").arg(exe).arg(&obj))
}
