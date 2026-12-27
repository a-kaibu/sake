//! ゲストの一覧 (guest/guests.toml) と、その一つ一つを i686 か x86-64 の Windows の実行ファイルにする手順。sake-testkit の build.rs が全てを作り、
//! CI の Windows のジョブ (`native-guest`) は確かめるものだけを作る。

use std::path::{Path, PathBuf};

use crate::{DllEntry, Language, Library, Machine, compile, each, import_library, link_dll, link_exe, resources};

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
pub enum Source {
    /// [`Language::C`]。
    #[default]
    #[serde(rename = "c")]
    C,
    /// [`Language::Cxx`]。
    #[serde(rename = "c++")]
    Cxx,
    /// [`Language::CxxAsynchronous`]。
    #[serde(rename = "c++-asynchronous")]
    CxxAsynchronous,
}

/// ゲストの実行ファイルの CPU (guests.toml の machine)。
#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Deserialize)]
pub enum Cpu {
    /// i686。
    #[default]
    #[serde(rename = "x86")]
    X86,
    /// x86-64。
    #[serde(rename = "x64")]
    X64,
}

impl From<Cpu> for Machine {
    fn from(cpu: Cpu) -> Self {
        match cpu {
            Cpu::X86 => Self::X86,
            Cpu::X64 => Self::X64,
        }
    }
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
pub struct Guest {
    /// guest/<名前>.c の名前。
    pub name: String,
    /// 何を確かめるゲストか。
    pub about: String,
    /// Windows 実機の標準出力の記録 (guest/<名前>.golden) がある。
    #[serde(default)]
    pub golden: bool,
    /// Windows 実機の終了コード (無ければ [`EXIT`])。
    pub exit: Option<u32>,
    /// Windows 実機の標準エラーの記録 (guest/<名前>.stderr) がある。
    #[serde(default)]
    pub stderr: bool,
    /// sake (実ホスト) を動かす ANSI コードページ (記録を測った Windows のもの)。
    #[serde(default = "codepage_default")]
    pub codepage: u16,
    /// ポップアップメニューを絵を描かずに開いて動かすゲスト (`sake run --undrawn-menus`)。画面の画素を書かないものだけ。
    #[serde(default)]
    pub undrawn_menus: bool,
    /// 動かすときの実行ファイルの名前 (無ければ `<名前>.exe`)。
    pub file: Option<String>,
    /// /SAFESEH で作る。
    #[serde(default = "safeseh_default")]
    pub safeseh: bool,
    /// 実行ファイルの CPU (既定 x86)。
    #[serde(default)]
    pub machine: Cpu,
    /// 源の言語。
    #[serde(default)]
    pub language: Source,
    /// コンソールの無い実行ファイル。
    #[serde(default)]
    pub gui: bool,
    /// 求める Windows の版 (サブシステムの版。無ければ 6.0)。枠の太さなどはこの版で変わる。
    pub windows: Option<String>,
    /// 実行ファイルの export (lld-link の引数)。
    #[serde(default)]
    pub exports: Vec<String>,
    /// golden を crates/*/tests/<name>.rs が自分で比べる (DLL・データ・引数が要る)。
    #[serde(default)]
    pub own: bool,
    /// own の golden を比べる試験のファイルの名前 (既定は `name`)。いくつかのゲストの出力を合わせて一つの表にするときに使う。
    pub tests: Option<String>,
    /// golden は Windows 実機で測った表で、sake は同じ出力を作らない (CI の Windows のジョブは実機だけで動かし、
    /// own の試験が表として使う)。own のゲストだけが持てる。
    #[serde(default)]
    pub measured_only: bool,
    /// CI の Windows が、OpenGL の互換パックを入れた後で動かす。
    #[serde(default)]
    pub compat: bool,
    /// 偽のホストの様々な振る舞いで比べる試験の作り方。
    #[serde(default)]
    pub behaviors: Behaviors,
    /// ゲストのコマンド行の引数 (実行ファイルの名前の後)。
    #[serde(default)]
    pub arguments: Vec<String>,
    /// ゲストの標準入力のパイプの中身 (無ければ標準入力は NUL)。
    pub stdin: Option<String>,
    /// 既定の分解能の時計で待ちの長さを測る。
    #[serde(default)]
    pub timed: bool,
    /// CI の Windows が、golden と、差分を当てた記録のどちらかで答える。
    #[serde(default)]
    pub two_ways: bool,
    /// CI の Windows の行のうち、初めと終わりが合えば終わりを置き換えて比べるもの。
    #[serde(default)]
    pub same: Vec<[String; 3]>,
}

/// 偽のホストの様々な振る舞いで比べる試験の作り方 (guest/guests.toml の behaviors)。
#[derive(Clone, Copy, Default, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Behaviors {
    /// 全ての振る舞い。
    #[default]
    Any,
    /// 命令の速さだけは既定のまま (画素にキャレットの点滅が写るゲスト)。
    Paced,
    /// 作らない (一度の実行が重いゲスト)。
    None,
}

impl Behaviors {
    /// `scenarios!` が分ける語。
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Behaviors::Any => "any",
            Behaviors::Paced => "paced",
            Behaviors::None => "none",
        }
    }
}

/// lld-link の既定の /SAFESEH で作る。SEH のハンドラを置くゲストは表を持たない像として作る: lld-link は
/// 登録したハンドラの表が空なら像に IMAGE_DLLCHARACTERISTICS_NO_SEH を立て、Windows はその像のハンドラを
/// 全て拒む (SafeSEH の表と NO_SEH は sehsafe と sehnoseh で確かめる)。
const fn safeseh_default() -> bool {
    true
}

impl Guest {
    /// 動かすときの実行ファイルの名前。
    #[must_use]
    pub fn file_name(&self) -> String {
        self.file.clone().unwrap_or_else(|| format!("{}.exe", self.name))
    }

    /// Windows 実機の終了コード。
    #[must_use]
    pub fn exit_code(&self) -> u32 {
        self.exit.unwrap_or(EXIT)
    }
}

/// 既定では、CI の Windows のコードページで比べる。
const fn codepage_default() -> u16 {
    1252
}

/// Windows 実機の既定の終了コード (ゲストの `return 42`)。
const EXIT: u32 = 42;

/// どれかの crate に、試験のファイル `tests` があるか。
fn tested(guest: &Path, tests: &str) -> bool {
    let crates = guest.parent().and_then(|root| std::fs::read_dir(root.join("crates")).ok());
    crates.into_iter().flatten().flatten().any(|part| part.path().join(format!("tests/{tests}.rs")).is_file())
}

/// 資源の宣言の、プロセスの ANSI コードページを日本語にする項目の終わり。
const JAPANESE_MANIFEST: &str = ">ja-JP</activeCodePage>";

/// `guest` の下の C の源 (名前.def を持つ DLL を除く) のうち、一覧の名前 `seen` に無いもの。
fn unlisted(guest: &Path, seen: &std::collections::BTreeSet<&str>) -> std::io::Result<Option<PathBuf>> {
    for entry in std::fs::read_dir(guest)? {
        let path = entry?.path();
        let known = path.file_stem().and_then(|name| name.to_str()).is_some_and(|name| seen.contains(name));
        if path.extension().is_some_and(|extension| extension == "c") && !known && !path.with_extension("def").is_file() {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

/// 一覧を読み、源が全て載っていることと、欄どうしと、記録・試験のファイルの有無が合うことを確かめる。
///
/// # Errors
///
/// 一覧を読めないか、合わない。
pub fn read(guest: &Path) -> Result<Vec<Guest>, String> {
    let path = guest.join(LIST);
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
        if entry.own && !tested(guest, tests) {
            return Err(format!("{}: {} は own なのに、どの crate にも tests/{tests}.rs が無い", path.display(), entry.name));
        }
        if !entry.safeseh && entry.machine == Cpu::X64 {
            return Err(format!("{}: {} は x64 なのに safeseh の欄がある (/SAFESEH は i686 だけ)", path.display(), entry.name));
        }
        if (entry.two_ways || !entry.same.is_empty()) && !guest.join("windows-2025").join(format!("{}.diff", entry.name)).is_file() {
            return Err(format!("{}: {} は two_ways か same があるのに guest/windows-2025/{}.diff が無い", path.display(), entry.name, entry.name));
        }
        if entry.arguments.iter().any(|argument| argument.is_empty() || argument.contains(|ch: char| ch.is_ascii_control())) {
            return Err(format!("{}: {} の arguments に空か制御文字を含む引数がある", path.display(), entry.name));
        }
        if entry.stderr && !entry.golden {
            return Err(format!("{}: {} は stderr があるのに golden が無い", path.display(), entry.name));
        }
        // Windows は、この宣言を持つ実行ファイルを CI でも 932 で動かす。
        let japanese = std::fs::read_to_string(guest.join(format!("{}.rc", entry.name))).is_ok_and(|text| text.contains(JAPANESE_MANIFEST));
        if japanese && entry.codepage != 932 {
            return Err(format!("{}: {} の資源はコードページを日本語にするのに codepage = 932 でない", path.display(), entry.name));
        }
    }
    if let Some(source) = unlisted(guest, &seen).map_err(|error| format!("{}: {error}", guest.display()))? {
        return Err(format!("{}: {} が無い (ビルドも Windows との比較もされない)", path.display(), source.display()));
    }
    Ok(list.guest)
}

/// DLL のゲスト (依存の先から)。guest/<名前>.def が export を決め、import ライブラリも作る。
const GUEST_DLLS: [&str; 9] = ["dllbase", "dllmod", "capture_owner_image", "plugbase", "plugtop", "plugside", "plugfail", "plugwide", "plughold"];
/// x64 の DLL のゲスト。x64 の実行ファイルのゲストが資源に持つ。
const X64_GUEST_DLLS: [&str; 1] = ["x64plug"];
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
/// import ライブラリを作る DLL の一覧の置き場 (guest/ からの名前)。一覧を源に書くと、DLL を足すたびに、CI が源のハッシュで残した native-guest を
/// 作り直すことになる。
const DLLS: &str = "libraries.txt";

/// import ライブラリを作る DLL の一覧。
fn dlls(guest: &Path) -> Result<Vec<String>, String> {
    let path = guest.join(DLLS);
    let text = std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let names: Vec<String> = text.lines().filter(|line| !line.starts_with('#')).map(str::to_owned).collect();
    let mut seen = std::collections::BTreeSet::new();
    match names.iter().find(|name| !seen.insert(name.as_str())) {
        Some(twice) => Err(format!("{}: {twice} が二度ある", path.display())),
        None => Ok(names),
    }
}

/// 実行ファイルに結合するライブラリ。
pub struct Libraries {
    /// i686 のもの。
    x86: Vec<PathBuf>,
    /// x86-64 のもの。
    x64: Vec<PathBuf>,
}

/// i686 の .def の行から、stdcall の飾り (@ と引数のバイト数) を取る。x64 の名前には飾りが無い。C++ の名前 (? で始まる) はそのまま。
#[must_use]
pub fn plain(line: &str) -> String {
    let name = line.split_whitespace().next().unwrap_or_default();
    match name.rsplit_once('@') {
        Some((front, bytes)) if !name.starts_with(['?', '@']) && !front.is_empty() && !bytes.is_empty() && bytes.bytes().all(|byte| byte.is_ascii_digit()) => line.replacen(name, front, 1),
        _ => line.to_owned(),
    }
}

/// x64 で名前が変わる C++ の行 (型の名札の片付けは、呼び方の飾りが違う)。
const WIDE_NAMES: [(&str, &str); 1] = [("??1type_info@@UAE@XZ", "??1type_info@@UEAA@XZ")];

/// i686 の .def の行 `line` の、x64 の .def の行。
#[must_use]
pub fn wide_line(line: &str) -> String {
    match WIDE_NAMES.iter().find(|(narrow, _)| *narrow == line) {
        Some((_, wide)) => (*wide).to_owned(),
        None => plain(line),
    }
}

/// i686 の `def` から、x64 の import ライブラリ `lib` を作る。
///
/// # Errors
///
/// `def` を読めないか、道具が失敗した。
pub fn wide_library(def: &Path, lib: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(def).map_err(|error| format!("{}: {error}", def.display()))?;
    let wide: String = text.lines().flat_map(|line| [wide_line(line), "\n".to_owned()]).collect();
    let made = lib.with_extension("def");
    // 変わらなければ書かず、ライブラリも作り直さない。
    if std::fs::read_to_string(&made).ok().as_deref() != Some(wide.as_str()) {
        std::fs::write(&made, wide).map_err(|error| format!("{}: {error}", made.display()))?;
    }
    import_library(Machine::X64, &made, lib)
}

/// import ライブラリと、DLL のゲストを `out` に作り、実行ファイルに結合するライブラリを返す。
///
/// # Errors
///
/// 道具が失敗した。
pub fn libraries(guest: &Path, out: &Path) -> Result<Libraries, String> {
    // C のランタイム (sake では sake-crt の DLL、Windows 実機では OS の DLL) の .def は guest/crt/ にある。
    let imported: Vec<(PathBuf, PathBuf)> = dlls(guest)?
        .iter()
        .map(|dll| (guest.join(format!("{dll}.def")), out.join(format!("{dll}.lib"))))
        .chain(RUNTIMES.iter().map(|dll| (guest.join("crt").join(format!("{dll}.def")), out.join(format!("{dll}.lib")))))
        .collect();
    each(&imported, |(def, lib)| import_library(Machine::X86, def, lib))?;
    let wide = out.join("x64");
    std::fs::create_dir_all(&wide).map_err(|error| format!("{}: {error}", wide.display()))?;
    let x64: Vec<(&Path, PathBuf)> = imported.iter().filter_map(|(def, lib)| Some((def.as_path(), wide.join(lib.file_name()?)))).collect();
    each(&x64, |(def, lib)| wide_library(def, lib))?;
    let x64: Vec<PathBuf> = x64.into_iter().map(|(_, lib)| lib).collect();
    let mut libs: Vec<PathBuf> = imported.into_iter().map(|(_, lib)| lib).collect();
    for name in GUEST_DLLS {
        let obj = compile(Machine::X86, guest, out, name, Language::C, &[])?;
        let lib = out.join(format!("{name}.lib"));
        let mut extra = vec![DLL_BASE];
        for (dll, export) in FORWARDS {
            if dll == name {
                extra.push(export);
            }
        }
        let (def, dll) = (guest.join(format!("{name}.def")), out.join(format!("{name}.dll")));
        link_dll(Library { machine: Machine::X86, def: &def, dll: &dll, implib: &lib, entry: DllEntry::DllMain }, &[obj], &libs, &extra)?;
        libs.push(lib);
    }
    for name in X64_GUEST_DLLS {
        let obj = compile(Machine::X64, guest, out, name, Language::C, &[])?;
        let (def, dll, implib) = (guest.join(format!("{name}.def")), out.join(format!("{name}.dll")), wide.join(format!("{name}.lib")));
        link_dll(Library { machine: Machine::X64, def: &def, dll: &dll, implib: &implib, entry: DllEntry::DllMain }, &[obj], &x64, &[])?;
    }
    Ok(Libraries { x86: libs, x64 })
}

/// `entry` の実行ファイル `out/<名前>.exe` を作る。`libs` は [`libraries`] の返したもの。
///
/// # Errors
///
/// 道具が失敗した。
pub fn executable(guest: &Path, out: &Path, libs: &Libraries, entry: &Guest) -> Result<PathBuf, String> {
    let name = entry.name.as_str();
    let machine = entry.machine.into();
    let libs = match entry.machine {
        Cpu::X86 => &libs.x86,
        Cpu::X64 => &libs.x64,
    };
    let mut objects = vec![compile(machine, guest, out, name, entry.language.into(), &[])?];
    objects.extend(resources(guest, out, name)?);
    let exe = out.join(format!("{name}.exe"));
    let mut extra: Vec<&str> = if entry.safeseh { Vec::new() } else { vec!["/SAFESEH:NO"] };
    let subsystem = [if entry.gui { "/subsystem:windows" } else { "/subsystem:console" }, entry.windows.as_deref().unwrap_or("6.0")].join(",");
    extra.push(&subsystem);
    extra.extend(entry.exports.iter().map(String::as_str));
    link_exe(machine, &objects, libs, &exe, &extra)?;
    Ok(exe)
}

/// 実機の設定を読み書きする小さい実行ファイル `out/<名前>.exe` を `guest/native/<名前>.c` から作る。
///
/// # Errors
///
/// 道具が失敗した。
pub fn helper(guest: &Path, out: &Path, libs: &Libraries, name: &str) -> Result<PathBuf, String> {
    let object = compile(Machine::X86, &guest.join("native"), out, name, Language::C, &[])?;
    let exe = out.join(format!("{name}.exe"));
    link_exe(Machine::X86, &[object], &libs.x86, &exe, &[])?;
    Ok(exe)
}
