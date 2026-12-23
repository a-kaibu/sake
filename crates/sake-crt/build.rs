//! guest/crt/ の C のランタイムを Windows の DLL としてビルドする。生成物は `OUT_DIR` に
//! 置き、リポジトリには入れない。道具 (clang・lld-link・llvm-dlltool) が無ければビルドを失敗させる。

use sake_guestbuild::guests::wide_library;
use sake_guestbuild::{compile, import_library, link_dll, DllEntry, Language, Library, Machine};

/// ビルドする DLL、望む基底 (空いていなければ再配置される)、C のファイル、(sake の他に) import する DLL、初期化の関数、CPU。
/// guest/crt/<名前>.def が export を決める。kernelbase と sakeweb は初期化する状態を持たないので、初期化の関数を置かない (読み込みで何も呼ばない)。
/// kernelbase64 は x64 のプログラムに置く kernelbase.dll で、同じ源から作り、x64 の置き場に同じ名前で置く。
/// sakeweb は IE の WebBrowser の部品 (ole32 の CoCreateInstance が使う間だけ読み込む) で、kernel32 と user32 の関数で作る。
const RUNTIMES: [(&str, &str, &[&str], &[&str], DllEntry, Machine); 4] = [
    ("msvcrt", "/base:0x77000000", &["msvcrt"], &["kernel32"], DllEntry::DllMain, Machine::X86),
    ("kernelbase", "/base:0x76F00000", &["kernelbase", "overlapped", "lane", "pool", "threadpool"], &["kernel32"], DllEntry::Absent, Machine::X86),
    ("kernelbase64", "/base:0x76E00000", &["kernelbase"], &["kernel32"], DllEntry::Absent, Machine::X64),
    ("sakeweb", "/base:0x76E00000", &["sakeweb"], &["kernel32", "user32"], DllEntry::Absent, Machine::X86),
];

fn build() -> Result<(), String> {
    // 縦断シナリオのゲストを変えただけで、sake と全ての試験を作り直さない。
    let (out, guest) = sake_guestbuild::dirs(&["crt", "kernel32.def", "sake.def"])?;
    let crt = guest.join("crt");
    let wide = out.join("x64");
    std::fs::create_dir_all(&wide).map_err(|error| format!("{}: {error}", wide.display()))?;
    // sake は互換層だけが持つ関数 (扱わない使い方で止める CrtUnsupported など)。
    for name in ["kernel32", "user32", "sake"] {
        let def = guest.join(format!("{name}.def"));
        import_library(Machine::X86, &def, &out.join(format!("{name}.lib")))?;
        wide_library(&def, &wide.join(format!("{name}.lib")))?;
    }
    for (name, base, sources, imports, entry, machine) in RUNTIMES {
        let dir = match machine {
            Machine::X86 => &out,
            Machine::X64 => &wide,
        };
        let objects = sources.iter().map(|source| compile(machine, &crt, dir, source, Language::C, &[])).collect::<Result<Vec<_>, _>>()?;
        let library = name.trim_end_matches("64");
        let dll = dir.join(format!("{library}.dll"));
        let implib = dir.join(format!("{library}.lib"));
        let libs: Vec<_> = imports.iter().chain(&["sake"]).map(|module| dir.join(format!("{module}.lib"))).collect();
        link_dll(Library { machine, def: &crt.join(format!("{name}.def")), dll: &dll, implib: &implib, entry }, &objects, &libs, &[base])?;
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    sake_guestbuild::main("C のランタイムをビルドできない", build)
}
