//! guest/crt/ の C のランタイムを、i686 の Windows の DLL としてビルドする。生成物は `OUT_DIR` に
//! 置き、リポジトリには入れない。道具 (clang・lld-link・llvm-dlltool) が無ければビルドを失敗させる。

use sake_guestbuild::{compile, import_library, link_dll, DllEntry, Library, Machine};

/// ビルドする DLL と望む基底 (空いていなければ再配置される)。guest/crt/<名前>.def が export を決める。
/// kernelbase は互換層の口 (sake) だけを import する (kernel32 の関数を結びつける先なので、kernel32 を import できない)。
/// kernelbase は初期化する状態を持たないので、初期化の関数を置かない (読み込みで何も呼ばない)。
const RUNTIMES: [(&str, &str, bool, DllEntry); 2] = [("msvcrt", "/base:0x77000000", true, DllEntry::DllMain), ("kernelbase", "/base:0x76F00000", false, DllEntry::Absent)];

fn build() -> Result<(), String> {
    // 縦断シナリオのゲストを変えただけで、sake と全ての試験を作り直さない。
    let (out, guest) = sake_guestbuild::dirs(&["crt", "kernel32.def", "sake.def"])?;
    let crt = guest.join("crt");
    let kernel32 = out.join("kernel32.lib");
    import_library(Machine::X86, &guest.join("kernel32.def"), &kernel32)?;
    // sake だけが持つ関数 (扱わない使い方で止める CrtUnsupported)。
    let sake = out.join("sake.lib");
    import_library(Machine::X86, &guest.join("sake.def"), &sake)?;
    for (name, base, imports_kernel32, entry) in RUNTIMES {
        let obj = compile(Machine::X86, &crt, &out, name, &[])?;
        let dll = out.join(format!("{name}.dll"));
        let implib = out.join(format!("{name}.lib"));
        let libs = if imports_kernel32 { vec![kernel32.clone(), sake.clone()] } else { vec![sake.clone()] };
        link_dll(Library { machine: Machine::X86, def: &crt.join(format!("{name}.def")), dll: &dll, implib: &implib, entry }, &[obj], &libs, &[base])?;
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    sake_guestbuild::main("C のランタイムをビルドできない", build)
}
