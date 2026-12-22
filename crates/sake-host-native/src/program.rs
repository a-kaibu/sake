//! 読んだ実行ファイルと、その隣の DLL・機械のフォントの組。

use std::path::PathBuf;

/// 実行ファイルと、同じディレクトリの DLL ([`super::read_program`])。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgramFiles {
    /// 実行ファイルの中身。
    pub image: Vec<u8>,
    /// 同じディレクトリの DLL (拡張子 .dll、大文字と小文字は区別しない) の名前と中身 (名前の順)。中身は実行するもの
    /// ([`ProgramFiles::with`]) と写さずに分け持つ。
    pub libraries: Vec<(String, std::rc::Rc<[u8]>)>,
    /// 実行ファイルのファイルの名前。
    pub file: String,
    /// 機械のフォントのファイル ([`super::read_fonts`]) の名前と中身 (名前の順)。既定は無し。
    pub fonts: Vec<(String, Vec<u8>)>,
}

impl ProgramFiles {
    /// 実行するもの ([`sake::run::Program`]: 実行ファイル、DLL、名前) として `use_it` へ渡す。
    ///
    /// # Errors
    ///
    /// 実行ファイルの名前が使えない (空か、制御文字かパスに使えない文字を含む)。
    ///
    /// # 契約
    /// - 拒む: 実行ファイルの名前が空か、制御文字か \ / : * ? " < > | を含めば、その理由の文 @test(a_program_is_read_with_the_dlls_beside_it)
    /// - 後: DLL と機械のフォントを添えて名前を付けた実行するものを `use_it` へ渡した結果 @test(a_program_is_read_with_the_dlls_beside_it) @test(machine_fonts_are_read_from_their_directory)
    pub fn with<R>(&self, use_it: impl FnOnce(sake::run::Program<'_>) -> R) -> Result<R, String> {
        let shelf: Vec<sake::run::Library<'_>> = self.libraries.iter().map(|(name, bytes)| sake::run::Library { name, bytes: std::rc::Rc::clone(bytes) }).collect();
        let fonts: Vec<sake::run::MachineFont<'_>> = self.fonts.iter().map(|(name, bytes)| sake::run::MachineFont { name, bytes }).collect();
        let name = sake::run::ExeName::new(&self.file).ok_or_else(|| format!("{}: 実行ファイルの名前は空でなく、制御文字と \\ / : * ? \" < > | を含まない", self.file))?;
        Ok(use_it(sake::run::Program::exe(&self.image).with_libraries(&shelf).with_fonts(&fonts).named(name)))
    }
}

/// 記憶域の根。`Path::parent` は名前だけの実行ファイルに空の道筋を返し、空の道筋のディレクトリは読めないので、
/// 空の道筋は現在のディレクトリ `.` にする。
///
/// # 契約
/// - 後: `root` が空なら `.`、そうでなければ `root` @test(an_empty_root_is_the_current_directory)
pub(super) fn storage_root(root: PathBuf) -> PathBuf {
    if root.as_os_str().is_empty() { PathBuf::from(".") } else { root }
}
