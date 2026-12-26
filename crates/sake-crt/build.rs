//! guest/crt/ の C のランタイムを Windows の DLL としてビルドする。生成物は `OUT_DIR` に
//! 置き、リポジトリには入れない。道具 (clang・lld-link・llvm-dlltool) が無ければビルドを失敗させる。

use sake_guestbuild::guests::{plain, wide_library};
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
    Runtime { name: "kernelbase64", base: "/base:0x76E00000", sources: &["kernelbase", "seh64"], imports: &["kernel32"], entry: DllEntry::Absent, machine: Machine::X64 },
    Runtime { name: "sakeweb", base: "/base:0x76E00000", sources: &["sakeweb"], imports: &["kernel32", "user32", "sakeuser32"], entry: DllEntry::Absent, machine: Machine::X86 },
];

/// 番地の幅を 32 ビットと決めて書いた所を誤りにする翻訳の指定 (ポインタと整数の型の食い違いは clang の初めからの警告)。
const WIDE_CHECKS: [&str; 1] = ["-Wshorten-64-to-32"];
/// [`WIDE_CHECKS`] が見つけるべき書き方。
const NARROWED: &str = "unsigned int narrowed(__SIZE_TYPE__ size) { return size; }\n";

/// msvcrt の部品を 64 ビットの形でも翻訳して、番地の幅を 32 ビットと決めた書き方を断る。x86 の例外の枠は含まない。断れることは、
/// 毎回 [`NARROWED`] で確かめる。
fn wide_check(crt: &std::path::Path, wide: &std::path::Path) -> Result<(), String> {
    compile(Machine::X64, crt, wide, "msvcrt", Language::C, &WIDE_CHECKS)?;
    let wrong = wide.join("narrowed.c");
    std::fs::write(&wrong, NARROWED).map_err(|error| format!("{}: {error}", wrong.display()))?;
    match compile(Machine::X64, wide, wide, "narrowed", Language::C, &WIDE_CHECKS) {
        Err(_) => Ok(()),
        Ok(_) => Err("64 ビットの翻訳が、幅を狭める書き方を見逃す".to_owned()),
    }
}

/// msvcrt.def のうち、x86 の例外の枠と飛び越し、x86 の呼び方の計算の名前。x64 の msvcrt.dll は持たない。
const X86_ONLY: [&str; 11] = ["_setjmp3", "longjmp", "_ftol", "_CIpow", "_except_handler3", "_XcptFilter", "_CxxThrowException", "__CxxFrameHandler", "??1type_info@@UAE@XZ", "?terminate@@YAXXZ", "_purecall"];

/// .def の一行 `line` が、x64 の msvcrt.dll に置かない名前か。
fn x86_only(line: &str) -> bool {
    let name = line.split(' ').next().and_then(|word| word.split('@').next()).unwrap_or_default();
    X86_ONLY.contains(&name) || line.starts_with("??1") || line.starts_with("?terminate")
}

/// x64 の msvcrt.dll を作る。.def は msvcrt.def から [`X86_ONLY`] と stdcall の飾りを除いたもの。
/// [`wide_check`] が作ったオブジェクトを使う。
fn wide_msvcrt(crt: &std::path::Path, wide: &std::path::Path) -> Result<(), String> {
    let source = crt.join("msvcrt.def");
    let text = std::fs::read_to_string(&source).map_err(|error| format!("{}: {error}", source.display()))?;
    let mut kept = String::new();
    for line in text.lines() {
        if !x86_only(line) {
            kept.push_str(&plain(line));
            kept.push('\n');
        }
    }
    // __try の言語のハンドラは kernelbase のもの (x64 の msvcrt.dll は kernel32 へ送る)。
    kept.push_str("__C_specific_handler=kernel32.__C_specific_handler\n");
    let def = wide.join("msvcrt-wide.def");
    std::fs::write(&def, kept).map_err(|error| format!("{}: {error}", def.display()))?;
    let guest = crt.parent().ok_or("guest が無い")?;
    let mut libs = Vec::new();
    for import in ["kernel32", "sake"] {
        let lib = wide.join(format!("{import}.lib"));
        wide_library(&guest.join(format!("{import}.def")), &lib)?;
        libs.push(lib);
    }
    let objects = [wide.join("msvcrt.obj")];
    let library = Library { machine: Machine::X64, def: &def, dll: &wide.join("msvcrt.dll"), implib: &wide.join("msvcrt-own.lib"), entry: DllEntry::DllMain };
    link_dll(library, &objects, &libs, &["/base:0x76D00000"])
}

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
    wide_check(&crt, &wide)?;
    wide_msvcrt(&crt, &wide)?;
    Ok(())
}

fn main() -> std::process::ExitCode {
    sake_guestbuild::main("C のランタイムをビルドできない", build)
}
