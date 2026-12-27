//! ゲストの C を i686 と x86-64 の Windows の実行ファイルと DLL、i386 の Linux の実行ファイルにする道具。build.rs から使う。
//!
//! 使う道具は clang、lld-link、ld.lld、llvm-dlltool、llvm-rc で、`SAKE_LLVM_BIN` を指定すればそのディレクトリの
//! ものを使う。道具が無ければ失敗を返す (呼び出し側はビルドを失敗させ、試験を黙って省かない)。

pub mod apart;
pub mod fonts;
pub mod guests;
pub mod mac;
pub mod native;
pub mod record;
pub mod tool;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::thread;

/// 道具の道筋。
#[must_use]
pub fn tool(name: &str) -> PathBuf {
    match env::var_os("SAKE_LLVM_BIN") {
        Some(dir) => Path::new(&dir).join(name),
        None => PathBuf::from(name),
    }
}

/// `command` を走らせ、成功しなければ、何を走らせたかを添えた失敗を返す。
///
/// # Errors
///
/// 起動できない、または成功しなかった。
pub fn run(command: &mut Command) -> Result<(), String> {
    let shown = format!("{command:?}");
    let status = command.status().map_err(|error| format!("{shown}: 起動できない: {error}"))?;
    if status.success() { Ok(()) } else { Err(format!("{shown}: {status}")) }
}

/// `made` を `command` で作る。前に同じコマンドで作った `made` が全ての材料 `from` より新しければ、作り直さない: ゲストは
/// 数百あり、一つ直すたびに全てを作り直すと、CI の実機との比較の時間の半分がビルドになる。
///
/// # Errors
///
/// コマンドが失敗したか、控えを書けない。
fn make(made: &Path, from: &[PathBuf], command: &mut Command) -> Result<(), String> {
    let at = |path: &Path| path.metadata().and_then(|kept| kept.modified());
    let name = made.file_name().ok_or_else(|| format!("{}: 名前が無い", made.display()))?;
    let note = made.with_file_name(format!("{}.made-by", name.display()));
    let shown = format!("{command:?}");
    if !from.is_empty()
        && fs::read_to_string(&note).is_ok_and(|kept| kept == shown)
        && let Ok(last) = at(made)
        && from.iter().all(|path| at(path).is_ok_and(|changed| changed < last))
    {
        return Ok(());
    }
    // 途中で止まったものを、次のビルドが出来上がったものと取り違えないように、控えを先に消す。
    if note.exists() {
        fs::remove_file(&note).map_err(|error| format!("{}: {error}", note.display()))?;
    }
    run(command)?;
    fs::write(&note, shown).map_err(|error| format!("{}: {error}", note.display()))
}

/// clang の -MD が書く `作るもの: 材料 材料 ..` の材料。長い行は `\` で折り、名前の空白には `\` を付ける。
fn taken(rule: &str) -> Vec<PathBuf> {
    let whole = rule.replace("\\\r\n", " ").replace("\\\n", " ");
    let Some((_, files)) = whole.split_once(": ") else { return Vec::new() };
    let mut found = Vec::new();
    let mut path = String::new();
    for word in files.split_whitespace() {
        if let Some(front) = word.strip_suffix('\\') {
            path.extend([front, " "]);
        } else {
            path.push_str(word);
            found.push(PathBuf::from(std::mem::take(&mut path)));
        }
    }
    found
}

/// `dir` の拡張子 `extension` のファイル。
fn with_extension(dir: &Path, extension: &str) -> Result<Vec<PathBuf>, String> {
    let failed = |error: std::io::Error| format!("{}: {error}", dir.display());
    let paths = fs::read_dir(dir).map_err(failed)?.map(|entry| Ok(entry.map_err(failed)?.path())).collect::<Result<Vec<PathBuf>, String>>()?;
    Ok(paths.into_iter().filter(|path| path.extension().is_some_and(|found| found == extension)).collect())
}

/// `items` の一つ一つに `work` を、計算機の並列の数だけ並べて行う (clang と lld-link の起動がビルドの時間のほとんどを占める)。
///
/// # Errors
///
/// `work` の失敗 (いくつもあれば、`items` の順で最も前のもの)。並びの残りは最後まで行う。
pub fn each<T: Sync>(items: &[T], work: impl Fn(&T) -> Result<(), String> + Sync) -> Result<(), String> {
    let queue = Mutex::new(items.iter().enumerate());
    let failures = Mutex::new(Vec::new());
    let worker = || {
        while let Some((at, item)) = queue.lock().ok().and_then(|mut queue| queue.next()) {
            if let Err(why) = work(item)
                && let Ok(mut failures) = failures.lock()
            {
                failures.push((at, why));
            }
        }
    };
    thread::scope(|scope| {
        for _ in 0..thread::available_parallelism().map_or(1, std::num::NonZero::get) {
            scope.spawn(worker);
        }
    });
    let failures = failures.into_inner().map_err(|_| "ビルドのスレッドが途中で止まった".to_owned())?;
    failures.into_iter().min().map_or(Ok(()), |(_, why)| Err(why))
}

/// Windows のゲストの機械。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Machine {
    /// i686 (PE32)。
    X86,
    /// x86-64 (PE32+)。
    X64,
}

impl Machine {
    /// clang の機械の引数。i686 では SSE の無い CPU の命令だけを使い、x86-64 では巻き戻しの表 (.pdata) を付ける。
    const fn clang(self) -> &'static [&'static str] {
        match self {
            Self::X86 => &["--target=i686-pc-windows-msvc", "-march=i686", "-mno-sse"],
            Self::X64 => &["--target=x86_64-pc-windows-msvc", "-fasynchronous-unwind-tables"],
        }
    }

    /// llvm-dlltool の -m の値。
    const fn dlltool(self) -> &'static str {
        match self {
            Self::X86 => "i386",
            Self::X64 => "i386:x86-64",
        }
    }

    /// lld-link の機械の引数。
    const fn link(self) -> &'static str {
        match self {
            Self::X86 => "/machine:x86",
            Self::X64 => "/machine:x64",
        }
    }
}

/// ゲストの源の言語。
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Language {
    /// C。
    #[default]
    C,
    /// C++ で、例外は `throw` だけが起こすと見る (cl.exe の /EHsc)。
    Cxx,
    /// C++ で、CPU の例外なども `catch (...)` で受ける (cl.exe の /EHa)。
    CxxAsynchronous,
}

impl Language {
    /// この言語で翻訳するために clang へ足す引数。静的な変数の初期化の排他 (C のランタイムの関数が要る) は使わない。
    #[must_use]
    pub const fn flags(self) -> &'static [&'static str] {
        match self {
            Self::C => &[],
            Self::Cxx => &["-x", "c++", "-fexceptions", "-fcxx-exceptions", "-fno-threadsafe-statics"],
            Self::CxxAsynchronous => &["-x", "c++", "-fexceptions", "-fcxx-exceptions", "-fno-threadsafe-statics", "-fasync-exceptions"],
        }
    }
}

/// `dir/<名前>.c` を `language` として `machine` のオブジェクト `out/<名前>.obj` にする。C のランタイムを使わない
/// (自前の入口、組み込み関数を呼ばない、スタックの検査を入れない)。`defines` はマクロの定義 (`-D..`)。関数の型を合わない型へ
/// 変えると、clang の版によらず断る。オブジェクトに作った時刻を書かないので、同じ材料からは同じバイト列ができる。
///
/// # Errors
///
/// clang が失敗した。
pub fn compile(machine: Machine, dir: &Path, out: &Path, name: &str, language: Language, defines: &[&str]) -> Result<PathBuf, String> {
    let obj = out.join(format!("{name}.obj"));
    let source = dir.join(format!("{name}.c"));
    // 取り込んだファイルは、前に作ったときに clang が書いた一覧で読む (無ければ作り直す)。
    let list = out.join(format!("{name}.d"));
    let from = fs::read_to_string(&list).map_or_else(|_| Vec::new(), |text| taken(&text));
    make(&obj, &from, Command::new(tool("clang"))
        .args(machine.clang())
        .args(defines)
        .args([
            "-Os",
            "-ffreestanding",
            "-fno-builtin",
            "-fno-stack-protector",
            "-mno-stack-arg-probe",
            // オブジェクトに作った時刻を書かない (同じ材料から同じ中身を作る)。
            "-mno-incremental-linker-compatible",
            "-Wall",
            "-Wextra",
            "-Wcast-function-type-strict",
            "-Werror",
            "-c",
        ])
        .args(["-MD", "-MF"])
        .arg(&list)
        .args(language.flags())
        .arg(&source)
        .arg("-o")
        .arg(&obj))?;
    Ok(obj)
}

/// Linux の実行ファイルの、スタックの実行の印 (PT_GNU_STACK)。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StackMark {
    /// スタックは実行できない。
    Data,
    /// 印が無い (古い道具で作った実行ファイルの形。読めるページは全て実行できる)。
    Absent,
}

/// Linux のゲストの CPU。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinuxCpu {
    /// i386。
    I386,
    /// Arm64。
    Arm64,
}

/// `dir/<名前>.c` を、静的に結合した Linux の実行ファイル `exe` にする。C のランタイムを使わない。
///
/// # Errors
///
/// clang か ld.lld が失敗した。
pub fn linux_exe(cpu: LinuxCpu, dir: &Path, name: &str, mark: StackMark, exe: &Path) -> Result<(), String> {
    let mark = match mark {
        StackMark::Data => "noexecstack",
        StackMark::Absent => "nognustack",
    };
    linux_link(cpu, dir, name, "-fno-pic", &["-static", "-z", mark], exe)
}

/// 番地の決まっていない Linux の実行ファイルの、動的リンカ。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Interpreter<'a> {
    /// PT_INTERP を置かない。
    Absent,
    /// PT_INTERP に名前を置く。
    Named(&'a str),
}

/// `dir/<名前>.c` を、番地の決まっていない (ET_DYN) Linux の実行ファイル `exe` にする。C のランタイムを使わない。
///
/// # Errors
///
/// clang か ld.lld が失敗した。
pub fn linux_relative(cpu: LinuxCpu, dir: &Path, name: &str, interpreter: Interpreter<'_>, exe: &Path) -> Result<(), String> {
    let interpreter = match interpreter {
        Interpreter::Absent => "--no-dynamic-linker".to_owned(),
        Interpreter::Named(path) => format!("--dynamic-linker={path}"),
    };
    linux_link(cpu, dir, name, "-fpie", &["-pie", &interpreter, "-z", "noexecstack"], exe)
}

/// `dir/<名前>.c` を、番地の扱い `code` で翻訳し、`link` で結合して `exe` にする。
fn linux_link(cpu: LinuxCpu, dir: &Path, name: &str, code: &str, link: &[&str], exe: &Path) -> Result<(), String> {
    let obj = exe.with_extension("o");
    let (target, emulation): (&[&str], _) = match cpu {
        LinuxCpu::I386 => (&["--target=i386-linux-gnu", "-march=i686", "-mno-sse"], "elf_i386"),
        LinuxCpu::Arm64 => (&["--target=aarch64-linux-gnu"], "aarch64linux"),
    };
    run(Command::new(tool("clang"))
        .args(target)
        .args(["-Os", "-ffreestanding", "-fno-builtin", "-fno-stack-protector", code, "-fomit-frame-pointer", "-fno-asynchronous-unwind-tables", "-Wall", "-Wextra", "-Werror", "-c"])
        .arg(dir.join(format!("{name}.c")))
        .arg("-o")
        .arg(&obj))?;
    run(Command::new(tool("ld.lld")).args(["-m", emulation, "--build-id=none"]).args(link).arg("-o").arg(exe).arg(&obj))
}

/// `dir/<名前>.rc` があれば、資源のファイル `out/<名前>.res` にする (無ければ `None`)。.rc は UTF-8 で書き、
/// `out` にビルドしたもの (DLL など) も名前だけで資源に取り込める。
///
/// # Errors
///
/// llvm-rc が失敗した。
pub fn resources(dir: &Path, out: &Path, name: &str) -> Result<Option<PathBuf>, String> {
    let rc = dir.join(format!("{name}.rc"));
    if !rc.exists() {
        return Ok(None);
    }
    let res = out.join(format!("{name}.res"));
    // .rc は他の .rc と、作った DLL を取り込む。
    let from = [with_extension(dir, "rc")?, with_extension(out, "dll")?].concat();
    make(&res, &from, Command::new(tool("llvm-rc")).args(["/nologo", "/C", "65001", "/I"]).arg(out).arg("/FO").arg(&res).arg(&rc))?;
    Ok(Some(res))
}

/// `def` (.def) から `machine` の import ライブラリ `lib` を作る。
///
/// # Errors
///
/// llvm-dlltool が失敗した。
pub fn import_library(machine: Machine, def: &Path, lib: &Path) -> Result<(), String> {
    make(lib, &[def.to_path_buf()], Command::new(tool("llvm-dlltool")).args(["-m", machine.dlltool(), "-k", "-d"]).arg(def).arg("-l").arg(lib))
}

/// DLL の初期化の関数。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DllEntry {
    /// `DllMain` を置き、読み込みと各スレッドの始まり・終わりで呼ばせる。
    DllMain,
    /// 初期化の関数を置かない (入口の RVA が 0 で、読み込み側は何も呼ばない)。
    Absent,
}

/// DLL の材料と出来上がり。
#[derive(Clone, Copy, Debug)]
pub struct Library<'a> {
    /// 機械。
    pub machine: Machine,
    /// export を決める .def。
    pub def: &'a Path,
    /// 作る DLL。
    pub dll: &'a Path,
    /// 作る import ライブラリ。
    pub implib: &'a Path,
    /// 初期化の関数。
    pub entry: DllEntry,
}

/// `library` の DLL と、その import ライブラリを作る。`extra` はコマンド行にそのまま足す (基底、転送の export など)。
///
/// # Errors
///
/// lld-link が失敗した。
pub fn link_dll(library: Library<'_>, objects: &[PathBuf], libs: &[PathBuf], extra: &[&str]) -> Result<(), String> {
    let Library { machine, def, dll, implib, entry } = library;
    let entry = match entry {
        DllEntry::DllMain => "/entry:DllMain",
        DllEntry::Absent => "/noentry",
    };
    let from = [objects, libs, &[def.to_path_buf()]].concat();
    make(dll, &from, Command::new(tool("lld-link"))
        .args(["/nologo", machine.link(), "/dll", entry, "/nodefaultlib", "/dynamicbase", "/Brepro"])
        .arg(format!("/def:{}", def.display()))
        .arg(format!("/out:{}", dll.display()))
        .arg(format!("/implib:{}", implib.display()))
        .args(extra)
        .args(objects)
        .args(libs))
}

/// 入口 `entry` の `machine` のコンソールの実行ファイル `exe` を、追加の引数 `extra` で作る。
///
/// # Errors
///
/// lld-link が失敗した。
pub fn link_exe(machine: Machine, objects: &[PathBuf], libs: &[PathBuf], exe: &Path, extra: &[&str]) -> Result<(), String> {
    let from = [objects, libs].concat();
    make(exe, &from, Command::new(tool("lld-link"))
        .args(["/nologo", machine.link(), "/subsystem:console", "/entry:entry", "/nodefaultlib", "/fixed:no", "/dynamicbase", "/Brepro"])
        .arg(format!("/out:{}", exe.display()))
        .args(extra)
        .args(objects)
        .args(libs))
}

/// build.rs の出力先 (`OUT_DIR`) と、リポジトリの guest/ の道筋。道具の場所と、guest/ の下の
/// `watched` (`""` は guest/ の全て) が変わればビルドし直すように cargo へ伝える。
///
/// # Errors
///
/// cargo が `OUT_DIR` か `CARGO_MANIFEST_DIR` を渡していない。
pub fn dirs(watched: &[&str]) -> Result<(PathBuf, PathBuf), String> {
    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or("OUT_DIR が無い")?);
    let guest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").ok_or("CARGO_MANIFEST_DIR が無い")?).join("../../guest");
    println!("cargo::rerun-if-env-changed=SAKE_LLVM_BIN");
    for name in watched {
        println!("cargo::rerun-if-changed={}", guest.join(name).display());
    }
    Ok((out, guest))
}

/// build.rs の main: `build` が失敗したら、`what` を添えて cargo にビルドを失敗させる。
pub fn main(what: &str, build: fn() -> Result<(), String>) -> std::process::ExitCode {
    match build() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(message) => {
            println!("cargo::error={what}: {message}");
            std::process::ExitCode::FAILURE
        }
    }
}
