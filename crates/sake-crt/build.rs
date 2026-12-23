//! guest/crt/ の C のランタイムを、i686 の Windows の DLL としてビルドする。生成物は `OUT_DIR` に
//! 置き、リポジトリには入れない。道具 (clang・lld-link・llvm-dlltool) が無ければビルドを失敗させる。

use sake_guestbuild::{compile, import_library, link_dll, DllEntry, Language, Library, Machine};

/// ビルドする DLL と望む基底 (空いていなければ再配置される)。guest/crt/<名前>.def が export を決める。
/// 三つ目の欄はビルドする C のファイル、四つ目の欄は import する DLL。
/// どれも互換層の口 (sake) を import し、他に四つ目の欄の DLL を import する。kernelbase は kernel32 の関数を結びつける先で、自分の中のスレッドの置き場も kernel32 を使う。
/// kernelbase と quartz は初期化する状態を持たないので、初期化の関数を置かない (読み込みで何も呼ばない)。
const RUNTIMES: [(&str, &str, &[&str], &[&str], DllEntry); 3] = [
    ("msvcrt", "/base:0x77000000", &["msvcrt"], &["kernel32"], DllEntry::DllMain),
    ("kernelbase", "/base:0x76F00000", &["kernelbase", "overlapped", "lane", "pool", "threadpool"], &["kernel32"], DllEntry::Absent),
    ("quartz", "/base:0x6F000000", &["quartz"], &["kernel32", "user32", "ole32", "dsound"], DllEntry::Absent),
];
/// どれかが import する DLL の、import の一覧 (guest/<名前>.def)。sake は、sake だけが持つ関数 (扱わない使い方で止める CrtUnsupported など)。
const IMPORTED: [&str; 5] = ["sake", "kernel32", "user32", "ole32", "dsound"];

fn build() -> Result<(), String> {
    // 縦断シナリオのゲストを変えただけで、sake と全ての試験を作り直さない。
    let (out, guest) = sake_guestbuild::dirs(&["crt", "kernel32.def", "user32.def", "ole32.def", "dsound.def", "sake.def"])?;
    let crt = guest.join("crt");
    let library = |name: &str| out.join(format!("{name}.lib"));
    for name in IMPORTED {
        import_library(Machine::X86, &guest.join(format!("{name}.def")), &library(name))?;
    }
    for (name, base, sources, imports, entry) in RUNTIMES {
        let objects = sources.iter().map(|source| compile(Machine::X86, &crt, &out, source, Language::C, &[])).collect::<Result<Vec<_>, _>>()?;
        let dll = out.join(format!("{name}.dll"));
        // import の一覧の名前が、上で作った DLL の一覧と重ならないようにする。
        let implib = out.join(format!("{name}-own.lib"));
        let libs: Vec<_> = imports.iter().chain(&["sake"]).map(|import| library(import)).collect();
        link_dll(Library { machine: Machine::X86, def: &crt.join(format!("{name}.def")), dll: &dll, implib: &implib, entry }, &objects, &libs, &[base])?;
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    sake_guestbuild::main("C のランタイムをビルドできない", build)
}
