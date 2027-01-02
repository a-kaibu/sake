//! ゲストの隣に置く DLL と、読み込みの一覧。

use super::*;

/// DLL のゲスト (依存の先から)。guest/<名前>.def が export を決め、import ライブラリも作る。
const GUEST_DLLS: [&str; 11] = ["datares", "imagedll", "dllbase", "dllmod", "capture_owner_image", "plugbase", "plugtop", "plugside", "plugfail", "plugwide", "plughold"];

/// x64 の DLL のゲスト。x64 の実行ファイルのゲストが資源に持つ。
const X64_GUEST_DLLS: [&str; 2] = ["x64plug", "x64imagedll"];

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
    pub(super) x86: Vec<PathBuf>,
    /// x86-64 のもの。
    pub(super) x64: Vec<PathBuf>,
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
        let mut objects = vec![obj];
        objects.extend(resources(guest, out, name)?);
        link_dll(Library { machine: Machine::X86, def: &def, dll: &dll, implib: &lib, entry: DllEntry::DllMain }, &objects, &libs, &extra)?;
        libs.push(lib);
    }
    for name in X64_GUEST_DLLS {
        let obj = compile(Machine::X64, guest, out, name, Language::C, &[])?;
        let (def, dll, implib) = (guest.join(format!("{name}.def")), out.join(format!("{name}.dll")), wide.join(format!("{name}.lib")));
        link_dll(Library { machine: Machine::X64, def: &def, dll: &dll, implib: &implib, entry: DllEntry::DllMain }, &[obj], &x64, &[])?;
    }
    Ok(Libraries { x86: libs, x64 })
}
