//! guest/crt/ の C のランタイムを、i686 の Windows の DLL としてビルドする。生成物は `OUT_DIR` に
//! 置き、リポジトリには入れない。道具 (clang・lld-link・llvm-dlltool) が無ければビルドを失敗させる。

use sake_guestbuild::{compile, import_library, link_dll, DllEntry, Language, Library, Machine};

/// ビルドする DLL と望む基底 (空いていなければ再配置される)。guest/crt/<名前>.def が export を決める。
/// kernelbase は初期化する状態を持たないので、初期化の関数を置かない (読み込みで何も呼ばない)。
/// 三つ目の欄はビルドする C のファイル。
const RUNTIMES: [(&str, &str, &[&str], DllEntry); 2] = [("msvcrt", "/base:0x77000000", &["msvcrt"], DllEntry::DllMain), ("kernelbase", "/base:0x76F00000", &["kernelbase", "overlapped", "lane", "pool", "threadpool"], DllEntry::Absent)];

fn build() -> Result<(), String> {
    // 縦断シナリオのゲストを変えただけで、sake と全ての試験を作り直さない。
    let (out, guest) = sake_guestbuild::dirs(&["crt", "kernel32.def", "sake.def"])?;
    let crt = guest.join("crt");
    let kernel32 = out.join("kernel32.lib");
    import_library(Machine::X86, &guest.join("kernel32.def"), &kernel32)?;
    // sake だけが持つ関数 (扱わない使い方で止める CrtUnsupported)。
    let sake = out.join("sake.lib");
    import_library(Machine::X86, &guest.join("sake.def"), &sake)?;
    for (name, base, sources, entry) in RUNTIMES {
        let objects = sources.iter().map(|source| compile(Machine::X86, &crt, &out, source, Language::C, &[])).collect::<Result<Vec<_>, _>>()?;
        let dll = out.join(format!("{name}.dll"));
        let implib = out.join(format!("{name}.lib"));
        link_dll(Library { machine: Machine::X86, def: &crt.join(format!("{name}.def")), dll: &dll, implib: &implib, entry }, &objects, &[kernel32.clone(), sake.clone()], &[base])?;
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    sake_guestbuild::main("C のランタイムをビルドできない", build)
}
