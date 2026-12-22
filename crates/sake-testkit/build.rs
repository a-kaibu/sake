//! guest/ のゲストを i686 の Windows の、guest/linux/ のゲストを i386 の Linux の実行ファイルとしてビルドし、ゲストの一覧 (guest/guests.toml) から
//! 定数と一覧 `GUESTS` の Rust (`OUT_DIR/guests.rs`) を作る。
//!
//! 使う道具は clang、lld-link、ld.lld、llvm-dlltool で、`SAKE_LLVM_BIN` を指定すればそのディレクトリの
//! ものを使う。道具が無ければビルドを失敗させる (試験を黙って省かない)。生成物は `OUT_DIR` に置き、
//! リポジトリには入れない。

// 作る表の整数の書き方は sake の build と同じもの (5 桁以上に区切り)。
#[path = "../sake/build/literal.rs"]
mod literal;

use std::fmt::Write as _;
use std::path::Path;

use sake_guestbuild::{compile, import_library, link_dll, link_exe, linux_exe, DllEntry, Language, LinuxCpu, StackMark};

/// ゲストの一覧の置き場 (guest/ からの名前)。
const LIST: &str = "guests.toml";

/// ゲストの一覧 (guest/guests.toml)。
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct List {
    guest: Vec<Guest>,
}

/// 源の言語の欄。
#[derive(Clone, Copy, Default, serde::Deserialize)]
enum Source {
    #[default]
    #[serde(rename = "c")]
    C,
    #[serde(rename = "c++")]
    Cxx,
    #[serde(rename = "c++-asynchronous")]
    CxxAsynchronous,
}

impl From<Source> for Language {
    fn from(source: Source) -> Self {
        match source {
            Source::C => Self::C,
            Source::Cxx => Self::Cxx,
            Source::CxxAsynchronous => Self::CxxAsynchronous,
        }
    }
}

/// 一つのゲスト。欄の意味は guest/guests.toml の頭に書く。
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Guest {
    name: String,
    about: String,
    #[serde(default)]
    golden: bool,
    exit: Option<u32>,
    #[serde(default)]
    stderr: bool,
    #[serde(default = "codepage_default")]
    codepage: u16,
    file: Option<String>,
    #[serde(default = "safeseh_default")]
    safeseh: bool,
    #[serde(default)]
    language: Source,
    #[serde(default)]
    gui: bool,
    #[serde(default)]
    exports: Vec<String>,
    /// golden を crates/sake/tests/<name>.rs が自分で比べる (DLL・データ・引数が要る)。
    #[serde(default)]
    own: bool,
    /// own の golden を比べる試験のファイルの名前 (既定は `name`)。いくつかのゲストの出力を合わせて一つの表にするときに使う。
    tests: Option<String>,
    /// golden は Windows 実機で測った表で、sake は同じ出力を作らない (CI の Windows のジョブは実機だけで動かし、
    /// own の試験が表として使う)。own のゲストだけが持てる。
    #[serde(default)]
    measured_only: bool,
    /// 偽のホストの様々な振る舞いでも比べる (既定)。false は一度の実行が重いゲスト。
    #[serde(default = "behaviors_default")]
    behaviors: bool,
    /// ゲストのコマンド行の引数 (実行ファイルの名前の後)。
    #[serde(default)]
    arguments: Vec<String>,
    /// ゲストの標準入力のパイプの中身 (無ければ標準入力は NUL)。
    stdin: Option<String>,
}

/// lld-link の既定の /SAFESEH で作る。SEH のハンドラを置くゲストは表を持たない像として作る: lld-link は
/// 登録したハンドラの表が空なら像に IMAGE_DLLCHARACTERISTICS_NO_SEH を立て、Windows はその像のハンドラを
/// 全て拒む (SafeSEH の表と NO_SEH は sehsafe と sehnoseh で確かめる)。
const fn safeseh_default() -> bool {
    true
}

/// 既定では、CI の Windows のコードページで比べる。
const fn codepage_default() -> u16 {
    1252
}

/// 既定では、偽のホストの様々な振る舞いでも比べる。
const fn behaviors_default() -> bool {
    true
}

/// Windows 実機の既定の終了コード (ゲストの `return 42`)。
const EXIT: u32 = 42;

/// 一覧を読む。
fn read_list(guest: &Path) -> Result<Vec<Guest>, String> {
    let path = guest.join(LIST);
    println!("cargo::rerun-if-changed={}", path.display());
    let text = std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let list: List = toml::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut seen = std::collections::BTreeSet::new();
    for entry in &list.guest {
        if !seen.insert(entry.name.as_str()) {
            return Err(format!("{}: {} が二度ある", path.display(), entry.name));
        }
        for (wanted, suffix) in [(entry.golden, "golden"), (entry.stderr, "stderr")] {
            if wanted != guest.join(format!("{}.{suffix}", entry.name)).is_file() {
                return Err(format!("{}: {} の {suffix} の欄と guest/{}.{suffix} の有無が違う", path.display(), entry.name, entry.name));
            }
        }
        if entry.measured_only && !entry.own {
            return Err(format!("{}: {} は measured_only なのに own でない (表として使う試験が要る)", path.display(), entry.name));
        }
        if entry.tests.is_some() && !entry.own {
            return Err(format!("{}: {} は tests があるのに own でない", path.display(), entry.name));
        }
        let tests = entry.tests.as_ref().unwrap_or(&entry.name);
        if entry.own && !guest.parent().is_some_and(|root| root.join(format!("crates/sake/tests/{tests}.rs")).is_file()) {
            return Err(format!("{}: {} は own なのに crates/sake/tests/{tests}.rs が無い", path.display(), entry.name));
        }
        // CI の Windows のジョブは引数を 0x1F で区切った一行で受け取る。
        if entry.arguments.iter().any(|argument| argument.is_empty() || argument.contains(|ch: char| ch.is_ascii_control())) {
            return Err(format!("{}: {} の arguments に空か制御文字を含む引数がある", path.display(), entry.name));
        }
        if entry.stderr && !entry.golden {
            return Err(format!("{}: {} は stderr があるのに golden が無い", path.display(), entry.name));
        }
    }
    Ok(list.guest)
}

/// 文字列を Rust の文字列の字句にする。
fn literal(text: &str) -> String {
    format!("{text:?}")
}

/// 一覧から定数と `GUESTS` の Rust を作る。
fn generate(list: &[Guest], guest: &Path) -> Result<String, std::fmt::Error> {
    let mut out = String::from("// guest/guests.toml から sake-testkit の build.rs が作る。手で直さない。\n\n");
    let mut table = String::new();
    for entry in list {
        let upper = entry.name.to_ascii_uppercase();
        let name = &entry.name;
        let file = entry.file.clone().unwrap_or_else(|| format!("{name}.exe"));
        writeln!(out, "/// {}", entry.about)?;
        writeln!(out, "pub const {upper}: &[u8] = include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{name}.exe\"));")?;
        // Windows 実機で書く出力のファイル (`guest/<名前>.<拡張子>`) の定数と、GUESTS の欄の式。
        let mut written = |kept: bool, extension: &str, what: &str| -> Result<String, std::fmt::Error> {
            if !kept {
                return Ok(String::from("None"));
            }
            let path = guest.join(format!("{name}.{extension}"));
            let constant = format!("{upper}_{}", extension.to_ascii_uppercase());
            writeln!(out, "/// `guest/{name}.c` が Windows 実機で書く{what} (`guest/{name}.{extension}`)。")?;
            writeln!(out, "pub const {constant}: &[u8] = include_bytes!({});", literal(&path.display().to_string()))?;
            Ok(format!("Some({constant})"))
        };
        let golden = written(entry.golden, "golden", "標準出力")?;
        let stderr = written(entry.stderr, "stderr", "標準エラー")?;
        let exit = entry.exit.unwrap_or(EXIT);
        if entry.golden || entry.exit.is_some() {
            writeln!(out, "/// `guest/{name}.c` の Windows 実機の終了コード。")?;
            writeln!(out, "pub const {upper}_EXIT: u32 = {exit};")?;
        }
        if entry.file.is_some() {
            writeln!(out, "/// `guest/{name}.c` を動かすときの実行ファイルの名前 (CI の Windows 実機も同じ名前で動かす)。")?;
            writeln!(out, "pub const {upper}_FILE: &str = {};", literal(&file))?;
        }
        writeln!(out)?;
        writeln!(
            table,
            "    Guest {{ name: {}, file: {}, exe: {upper}, golden: {golden}, stderr: {stderr}, exit: {exit}, codepage: {}, sake: {}, arguments: &{:?}, stdin: {:?} }},",
            literal(name),
            literal(&file),
            entry.codepage,
            !entry.measured_only,
            entry.arguments,
            entry.stdin,
        )?;
    }
    let golden: Vec<String> = list.iter().enumerate().filter(|(_, entry)| entry.golden && !entry.own).map(|(index, entry)| format!("{} {index} {}", entry.name, entry.behaviors)).collect();
    writeln!(out, "/// golden のあるゲストごとに、名前と [`GUESTS`] の番号と振る舞いの性質試験を作るかを並べて `$m!` を呼ぶ (縦断シナリオの試験をゲストごとに作る)。")?;
    writeln!(out, "#[macro_export]\nmacro_rules! each_golden_guest {{\n    ($m:ident) => {{\n        $m! {{ {} }}\n    }};\n}}\n", golden.join(" "))?;
    writeln!(out, "/// 全てのゲスト (guest/guests.toml の順。CI の Windows 実機はこの順に golden のあるゲストを動かす)。")?;
    writeln!(out, "pub static GUESTS: [Guest; {}] = [\n{table}];", list.len())?;
    Ok(out)
}


/// DLL のゲスト (依存の先から)。guest/<名前>.def が export を決め、import ライブラリも作る。
const GUEST_DLLS: [&str; 9] = ["dllbase", "dllmod", "capture_owner_image", "plugbase", "plugtop", "plugside", "plugfail", "plugwide", "plughold"];
/// DLL のゲストの、別の DLL への転送の export。.def に書くと lld-link が i386 の名前の飾り (先頭の
/// `_`) を転送先に付けてしまうので、コマンド行の /export で渡す。
const FORWARDS: [(&str, &str); 2] = [
    ("dllmod", "/export:forwarded_thread_id=KERNEL32.GetCurrentThreadId"),
    ("dllmod", "/export:forwarded_count=dllbase.log_count"),
];
/// DLL のゲストが望む基底 (どれも同じなので、一つを除いて再配置される)。
const DLL_BASE: &str = "/base:0x10000000";
/// import ライブラリを作る C のランタイムの DLL (guest/crt/<名前>.def)。
const RUNTIMES: [&str; 1] = ["msvcrt"];
/// import ライブラリを作る DLL。
const DLLS: [&str; 27] = ["kernel32", "user32", "gdi32", "winmm", "ddraw", "advapi32", "ole32", "oleaut32", "comctl32", "comdlg32", "version", "shell32", "mpr", "msvfw32", "dsound", "ws2_32", "imm32", "shlwapi", "gdiplus", "d3d8", "d3d9", "msacm32", "dinput", "dinput8", "d3dx9_35", "d2d1", "dwrite"];

/// Linux のゲスト (guest/linux/<名前>.c) と、作る実行ファイルの名前と印。
const LINUX_GUESTS: [(LinuxCpu, &str, &str, StackMark); 24] = [
    (LinuxCpu::I386, "echo", "echo", StackMark::Data),
    (LinuxCpu::I386, "cat", "cat", StackMark::Data),
    (LinuxCpu::I386, "sort", "sort", StackMark::Data),
    (LinuxCpu::I386, "stack", "stack", StackMark::Data),
    (LinuxCpu::I386, "fault", "fault", StackMark::Data),
    (LinuxCpu::I386, "fault", "fault-unmarked", StackMark::Absent),
    (LinuxCpu::I386, "transfer", "transfer", StackMark::Data),
    (LinuxCpu::I386, "memory", "memory", StackMark::Data),
    (LinuxCpu::I386, "memory", "memory-unmarked", StackMark::Absent),
    (LinuxCpu::I386, "segment", "segment", StackMark::Data),
    (LinuxCpu::I386, "startup", "startup", StackMark::Data),
    (LinuxCpu::I386, "signal", "signal", StackMark::Data),
    (LinuxCpu::I386, "runtime", "runtime", StackMark::Data),
    (LinuxCpu::Arm64, "echo", "arm64-echo", StackMark::Data),
    (LinuxCpu::Arm64, "cat", "arm64-cat", StackMark::Data),
    (LinuxCpu::Arm64, "sort", "arm64-sort", StackMark::Data),
    (LinuxCpu::Arm64, "stack", "arm64-stack", StackMark::Data),
    (LinuxCpu::Arm64, "fault", "arm64-fault", StackMark::Data),
    (LinuxCpu::Arm64, "transfer", "arm64-transfer", StackMark::Data),
    (LinuxCpu::Arm64, "memory", "arm64-memory", StackMark::Data),
    (LinuxCpu::Arm64, "startup", "arm64-startup", StackMark::Data),
    (LinuxCpu::Arm64, "signal", "arm64-signal", StackMark::Data),
    (LinuxCpu::Arm64, "runtime", "arm64-runtime", StackMark::Data),
    (LinuxCpu::Arm64, "memory", "arm64-memory-unmarked", StackMark::Absent),
];

fn build() -> Result<(), String> {
    let (out, guest) = sake_guestbuild::dirs(&[""])?;
    let mut libs = Vec::new();
    for dll in DLLS {
        let lib = out.join(format!("{dll}.lib"));
        import_library(&guest.join(format!("{dll}.def")), &lib)?;
        libs.push(lib);
    }
    // C のランタイム (sake では sake-crt の DLL、Windows 実機では OS の DLL) の import ライブラリ。
    for runtime in RUNTIMES {
        let lib = out.join(format!("{runtime}.lib"));
        import_library(&guest.join("crt").join(format!("{runtime}.def")), &lib)?;
        libs.push(lib);
    }
    for name in GUEST_DLLS {
        let obj = compile(&guest, &out, name, Language::C)?;
        let dll = out.join(format!("{name}.dll"));
        let lib = out.join(format!("{name}.lib"));
        let mut extra = vec![DLL_BASE];
        extra.extend(FORWARDS.iter().filter(|(dll, _)| *dll == name).map(|(_, export)| *export));
        link_dll(&[obj], &libs, &guest.join(format!("{name}.def")), &dll, &lib, DllEntry::DllMain, &extra)?;
        libs.push(lib);
    }
    let list = read_list(&guest)?;
    sake_guestbuild::each(&list, |entry| {
        let name = entry.name.as_str();
        let mut objects = vec![compile(&guest, &out, name, entry.language.into())?];
        objects.extend(sake_guestbuild::resources(&guest, &out, name)?);
        let exe = out.join(format!("{name}.exe"));
        let mut extra: Vec<&str> = if entry.safeseh { Vec::new() } else { vec!["/SAFESEH:NO"] };
        if entry.gui {
            extra.push("/subsystem:windows");
        }
        extra.extend(entry.exports.iter().map(String::as_str));
        link_exe(&objects, &libs, &exe, &extra)
    })?;
    sake_guestbuild::each(&LINUX_GUESTS, |(cpu, source, name, mark)| linux_exe(*cpu, &guest.join("linux"), source, *mark, &out.join(format!("linux-{name}.elf"))))?;
    let code = generate(&list, &guest).map_err(|error| format!("guests.rs: {error}"))?;
    let path = out.join("guests.rs");
    std::fs::write(&path, literal::readable(&code)).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(())
}

fn main() -> std::process::ExitCode {
    sake_guestbuild::main("ゲストをビルドできない", build)
}
