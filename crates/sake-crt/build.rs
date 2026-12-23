//! guest/crt/ の C のランタイムを、i686 の Windows の DLL としてビルドする。生成物は `OUT_DIR` に
//! 置き、リポジトリには入れない。道具 (clang・lld-link・llvm-dlltool) が無ければビルドを失敗させる。

use sake_guestbuild::{compile, import_library, link_dll, DllEntry, Language, Library, Machine};

/// ビルドする DLL と望む基底 (空いていなければ再配置される)。guest/crt/<名前>.def が export を決める。
/// sakeweb は IE の WebBrowser の部品 (ole32 の CoCreateInstance が使う間だけ読み込む) で、kernel32 と user32 の関数で作る。
/// kernelbase と sakeweb は初期化する状態を持たないので、初期化の関数を置かない (読み込みで何も呼ばない)。
/// 三つ目の欄はビルドする C のファイル、四つ目は (sake の他に) import する DLL。
const RUNTIMES: [(&str, &str, &[&str], &[&str], DllEntry); 3] = [
    ("msvcrt", "/base:0x77000000", &["msvcrt"], &["kernel32"], DllEntry::DllMain),
    ("kernelbase", "/base:0x76F00000", &["kernelbase", "overlapped", "lane", "pool", "threadpool"], &["kernel32"], DllEntry::Absent),
    ("sakeweb", "/base:0x76E00000", &["sakeweb"], &["kernel32", "user32"], DllEntry::Absent),
];

fn build() -> Result<(), String> {
    // 縦断シナリオのゲストを変えただけで、sake と全ての試験を作り直さない。
    let (out, guest) = sake_guestbuild::dirs(&["crt", "kernel32.def", "sake.def"])?;
    let crt = guest.join("crt");
    // sake は互換層だけが持つ関数 (扱わない使い方で止める CrtUnsupported など)。
    for module in ["kernel32", "user32", "sake"] {
        import_library(Machine::X86, &guest.join(format!("{module}.def")), &out.join(format!("{module}.lib")))?;
    }
    for (name, base, sources, imports, entry) in RUNTIMES {
        let objects = sources.iter().map(|source| compile(Machine::X86, &crt, &out, source, Language::C, &[])).collect::<Result<Vec<_>, _>>()?;
        let dll = out.join(format!("{name}.dll"));
        let implib = out.join(format!("{name}.lib"));
        let libs: Vec<_> = imports.iter().chain(&["sake"]).map(|module| out.join(format!("{module}.lib"))).collect();
        link_dll(Library { machine: Machine::X86, def: &crt.join(format!("{name}.def")), dll: &dll, implib: &implib, entry }, &objects, &libs, &[base])?;
    }
    let embedded: Vec<String> = RUNTIMES.iter().map(|(name, ..)| format!("(\"{name}.dll\", include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{name}.dll\")))")).collect();
    std::fs::write(out.join("embedded.rs"), format!("&[{}]", embedded.join(", "))).map_err(|error| format!("embedded.rs: {error}"))
}

fn main() -> std::process::ExitCode {
    sake_guestbuild::main("C のランタイムをビルドできない", build)
}
