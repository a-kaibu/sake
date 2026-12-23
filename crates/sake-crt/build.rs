//! guest/crt/ の C のランタイムを Windows の DLL としてビルドする。生成物は `OUT_DIR` に
//! 置き、リポジトリには入れない。道具 (clang・lld-link・llvm-dlltool) が無ければビルドを失敗させる。

use sake_guestbuild::guests::wide_library;
use sake_guestbuild::{compile, import_library, link_dll, DllEntry, Language, Library, Machine};

/// ビルドする DLL、望む基底 (空いていなければ再配置される)、C のファイル、初期化の関数、CPU。guest/crt/<名前>.def が export を決める。
/// kernelbase は初期化する状態を持たないので、初期化の関数を置かない (読み込みで何も呼ばない)。kernelbase64 は x64 のプログラムに置く
/// kernelbase.dll で、同じ源から作り、x64 の置き場に同じ名前で置く。
const RUNTIMES: [(&str, &str, &[&str], DllEntry, Machine); 3] = [
    ("msvcrt", "/base:0x77000000", &["msvcrt"], DllEntry::DllMain, Machine::X86),
    ("kernelbase", "/base:0x76F00000", &["kernelbase", "overlapped", "lane", "pool", "threadpool"], DllEntry::Absent, Machine::X86),
    ("kernelbase64", "/base:0x76E00000", &["kernelbase"], DllEntry::Absent, Machine::X64),
];

fn build() -> Result<(), String> {
    // 縦断シナリオのゲストを変えただけで、sake と全ての試験を作り直さない。
    let (out, guest) = sake_guestbuild::dirs(&["crt", "kernel32.def", "sake.def"])?;
    let crt = guest.join("crt");
    let wide = out.join("x64");
    std::fs::create_dir_all(&wide).map_err(|error| format!("{}: {error}", wide.display()))?;
    // 二つ目の sake.def は、sake だけが持つ関数 (扱わない使い方で止める CrtUnsupported など)。
    let mut narrow_libs = Vec::new();
    let mut wide_libs = Vec::new();
    for name in ["kernel32", "sake"] {
        let def = guest.join(format!("{name}.def"));
        let (narrow_lib, wide_lib) = (out.join(format!("{name}.lib")), wide.join(format!("{name}.lib")));
        import_library(Machine::X86, &def, &narrow_lib)?;
        wide_library(&def, &wide_lib)?;
        narrow_libs.push(narrow_lib);
        wide_libs.push(wide_lib);
    }
    for (name, base, sources, entry, machine) in RUNTIMES {
        let (dir, libs) = match machine {
            Machine::X86 => (&out, &narrow_libs),
            Machine::X64 => (&wide, &wide_libs),
        };
        let objects = sources.iter().map(|source| compile(machine, &crt, dir, source, Language::C, &[])).collect::<Result<Vec<_>, _>>()?;
        let library = name.trim_end_matches("64");
        let dll = dir.join(format!("{library}.dll"));
        let implib = dir.join(format!("{library}.lib"));
        link_dll(Library { machine, def: &crt.join(format!("{name}.def")), dll: &dll, implib: &implib, entry }, &objects, libs, &[base])?;
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    sake_guestbuild::main("C のランタイムをビルドできない", build)
}
