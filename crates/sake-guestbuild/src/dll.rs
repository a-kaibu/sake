//! DLL と読み込みの一覧を作る。

use super::*;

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
