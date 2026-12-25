//! guest/crt/ の C のランタイムを Windows の DLL としてビルドする。生成物は `OUT_DIR` に
//! 置き、リポジトリには入れない。道具 (clang・lld-link・llvm-dlltool) が無ければビルドを失敗させる。

use sake_guestbuild::guests::wide_library;
use sake_guestbuild::{compile, import_library, link_dll, DllEntry, Language, Library, Machine};

/// ビルドする DLL。guest/crt/<名前>.def が export を決める。
struct Runtime {
    name: &'static str,
    /// 望む基底 (空いていなければ再配置される)。
    base: &'static str,
    /// C のファイル。
    sources: &'static [&'static str],
    /// import する DLL (どれも、他に互換層の口 sake を import する)。
    imports: &'static [&'static str],
    entry: DllEntry,
    machine: Machine,
}

/// kernelbase は kernel32 の関数を結びつける先で、自分の中のスレッドの置き場も kernel32 を使う。kernelbase・quartz・sakeweb は初期化する状態を
/// 持たないので、初期化の関数を置かない (読み込みで何も呼ばない)。kernelbase64 は x64 のプログラムに置く kernelbase.dll で、同じ源から作り、
/// x64 の置き場に同じ名前で置く。sakeweb は IE の WebBrowser の部品で、ole32 の CoCreateInstance が使う間だけ読み込む。
const RUNTIMES: [Runtime; 5] = [
    Runtime { name: "msvcrt", base: "/base:0x77000000", sources: &["msvcrt"], imports: &["kernel32"], entry: DllEntry::DllMain, machine: Machine::X86 },
    Runtime { name: "kernelbase", base: "/base:0x76F00000", sources: &["kernelbase", "overlapped", "lane", "pool", "threadpool", "pipecall"], imports: &["kernel32", "sakeuser32"], entry: DllEntry::Absent, machine: Machine::X86 },
    Runtime { name: "quartz", base: "/base:0x6F000000", sources: &["quartz"], imports: &["kernel32", "user32", "ole32", "dsound", "sakequartz"], entry: DllEntry::Absent, machine: Machine::X86 },
    Runtime { name: "kernelbase64", base: "/base:0x76E00000", sources: &["kernelbase"], imports: &["kernel32"], entry: DllEntry::Absent, machine: Machine::X64 },
    Runtime { name: "sakeweb", base: "/base:0x76E00000", sources: &["sakeweb"], imports: &["kernel32", "user32", "sakeuser32"], entry: DllEntry::Absent, machine: Machine::X86 },
];

fn build() -> Result<(), String> {
    // 縦断シナリオのゲストを変えただけで、sake と全ての試験を作り直さない。
    let (out, guest) = sake_guestbuild::dirs(&["crt", "kernel32.def", "user32.def", "ole32.def", "dsound.def", "sake.def", "sakequartz.def", "sakeuser32.def"])?;
    let crt = guest.join("crt");
    let wide = out.join("x64");
    std::fs::create_dir_all(&wide).map_err(|error| format!("{}: {error}", wide.display()))?;
    for Runtime { name, base, sources, imports, entry, machine } in RUNTIMES {
        let dir = match machine {
            Machine::X86 => &out,
            Machine::X64 => &wide,
        };
        // sakequartz.def は quartz だけが呼ぶ、動画の復号と音楽の口。sakeuser32.def は、kernelbase の PeekMessageA と sakeweb が user32 に頼む口。sake.def は、sake だけが持つ関数 (扱わない使い方で止める CrtUnsupported など)。
        let mut libs = Vec::new();
        for import in imports.iter().chain(&["sake"]) {
            let (def, lib) = (guest.join(format!("{import}.def")), dir.join(format!("{import}.lib")));
            match machine {
                Machine::X86 => import_library(machine, &def, &lib)?,
                Machine::X64 => wide_library(&def, &lib)?,
            }
            libs.push(lib);
        }
        let objects = sources.iter().map(|source| compile(machine, &crt, dir, source, Language::C, &[])).collect::<Result<Vec<_>, _>>()?;
        let library = name.trim_end_matches("64");
        let dll = dir.join(format!("{library}.dll"));
        // import の一覧の名前が、上で作った DLL の一覧と重ならないようにする。
        let implib = dir.join(format!("{library}-own.lib"));
        link_dll(Library { machine, def: &crt.join(format!("{name}.def")), dll: &dll, implib: &implib, entry }, &objects, &libs, &[base])?;
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    sake_guestbuild::main("C のランタイムをビルドできない", build)
}
