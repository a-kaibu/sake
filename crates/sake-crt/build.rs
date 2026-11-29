//! guest/crt/ の C のランタイムを、i686 の Windows の DLL としてビルドする。生成物は `OUT_DIR` に
//! 置き、リポジトリには入れない。道具 (clang・lld-link・llvm-dlltool) が無ければビルドを失敗させる。

use sake_guestbuild::{compile, import_library, link_dll};

/// ビルドする DLL。guest/crt/<名前>.def が export を決める。
const RUNTIMES: [&str; 1] = ["msvcrt"];
/// 望む基底 (Windows の msvcrt.dll と同じく、空いていなければ再配置される)。
const BASE: &str = "/base:0x77000000";

fn build() -> Result<(), String> {
    let (out, guest) = sake_guestbuild::dirs()?;
    let crt = guest.join("crt");
    let kernel32 = out.join("kernel32.lib");
    import_library(&guest.join("kernel32.def"), &kernel32)?;
    // sake だけが持つ関数 (扱わない使い方で止める CrtUnsupported)。
    let sake = out.join("sake.lib");
    import_library(&guest.join("sake.def"), &sake)?;
    for name in RUNTIMES {
        let obj = compile(&crt, &out, name)?;
        let dll = out.join(format!("{name}.dll"));
        let implib = out.join(format!("{name}.lib"));
        link_dll(&[obj], &[kernel32.clone(), sake.clone()], &crt.join(format!("{name}.def")), &dll, &implib, &[BASE])?;
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    sake_guestbuild::main("C のランタイムをビルドできない", build)
}
