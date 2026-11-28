//! guest/ のゲストを、i686 の Windows の実行ファイルとしてビルドする。
//!
//! 使う道具は clang、lld-link、llvm-dlltool で、`SAKE_LLVM_BIN` を指定すればそのディレクトリの
//! ものを使う。道具が無ければビルドを失敗させる (試験を黙って省かない)。生成物は `OUT_DIR` に置き、
//! リポジトリには入れない。

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

/// ビルドするゲスト。
const GUESTS: [&str; 14] = ["headless", "exit_during_read", "window", "gdi", "audio", "input", "gui", "ddraw", "compute", "tls", "critsec", "dll", "x87", "cp932"];
/// DLL のゲスト (依存の先から)。guest/<名前>.def が export を決め、import ライブラリも作る。
const GUEST_DLLS: [&str; 2] = ["dllbase", "dllmod"];
/// DLL のゲストの、別の DLL への転送の export。.def に書くと lld-link が i386 の名前の飾り (先頭の
/// `_`) を転送先に付けてしまうので、コマンド行の /export で渡す。
const FORWARDS: [(&str, &str); 2] = [
    ("dllmod", "/export:forwarded_thread_id=KERNEL32.GetCurrentThreadId"),
    ("dllmod", "/export:forwarded_count=dllbase.log_count"),
];
/// DLL のゲストが望む基底 (どれも同じなので、一つを除いて再配置される)。
const DLL_BASE: &str = "/base:0x10000000";
/// import ライブラリを作る DLL。
const DLLS: [&str; 5] = ["kernel32", "user32", "gdi32", "winmm", "ddraw"];

fn tool(name: &str) -> PathBuf {
    match env::var_os("SAKE_LLVM_BIN") {
        Some(dir) => Path::new(&dir).join(name),
        None => PathBuf::from(name),
    }
}

fn run(command: &mut Command) -> Result<(), String> {
    let shown = format!("{command:?}");
    let status = command.status().map_err(|error| format!("{shown}: 起動できない: {error}"))?;
    if status.success() { Ok(()) } else { Err(format!("{shown}: {status}")) }
}

fn build() -> Result<(), String> {
    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or("OUT_DIR が無い")?);
    let guest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").ok_or("CARGO_MANIFEST_DIR が無い")?).join("../../guest");
    println!("cargo::rerun-if-env-changed=SAKE_LLVM_BIN");
    println!("cargo::rerun-if-changed={}", guest.display());
    let mut libs = Vec::new();
    for dll in DLLS {
        let lib = out.join(format!("{dll}.lib"));
        run(Command::new(tool("llvm-dlltool")).args(["-m", "i386", "-k", "-d"]).arg(guest.join(format!("{dll}.def"))).arg("-l").arg(&lib))?;
        libs.push(lib);
    }
    for name in GUEST_DLLS {
        let obj = compile(&guest, &out, name)?;
        let dll = out.join(format!("{name}.dll"));
        let lib = out.join(format!("{name}.lib"));
        run(Command::new(tool("lld-link"))
            .args(["/nologo", "/machine:x86", "/dll", "/entry:DllMain", "/nodefaultlib", "/dynamicbase", "/Brepro", DLL_BASE])
            .arg(format!("/def:{}", guest.join(format!("{name}.def")).display()))
            .arg(format!("/out:{}", dll.display()))
            .arg(format!("/implib:{}", lib.display()))
            .args(FORWARDS.iter().filter(|(dll, _)| *dll == name).map(|(_, export)| export))
            .arg(&obj)
            .args(&libs))?;
        libs.push(lib);
    }
    for name in GUESTS {
        let obj = compile(&guest, &out, name)?;
        let exe = out.join(format!("{name}.exe"));
        run(Command::new(tool("lld-link"))
            .args(["/nologo", "/machine:x86", "/subsystem:console", "/entry:entry", "/nodefaultlib", "/fixed:no", "/dynamicbase", "/Brepro"])
            .arg(format!("/out:{}", exe.display()))
            .arg(&obj)
            .args(&libs))?;
    }
    Ok(())
}

/// guest/<名前>.c を i686 のオブジェクトにする。
fn compile(guest: &Path, out: &Path, name: &str) -> Result<PathBuf, String> {
    let obj = out.join(format!("{name}.obj"));
    run(Command::new(tool("clang"))
        .args([
            "--target=i686-pc-windows-msvc",
            "-march=i686",
            "-mno-sse",
            "-Os",
            "-ffreestanding",
            "-fno-builtin",
            "-fno-stack-protector",
            "-mno-stack-arg-probe",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-c",
        ])
        .arg(guest.join(format!("{name}.c")))
        .arg("-o")
        .arg(&obj))?;
    Ok(obj)
}

fn main() -> std::process::ExitCode {
    match build() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(message) => {
            println!("cargo::error=ゲストをビルドできない: {message}");
            std::process::ExitCode::FAILURE
        }
    }
}
