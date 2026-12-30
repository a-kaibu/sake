//! 走らせる前に読む物と、計測の時計。

use super::*;

/// プロファイラー ([`sake_meter::recorder::Recorder`]) の時計: 作った時からの実時間 (ナノ秒)。
#[derive(Debug)]
pub struct MeterClock(std::time::Instant);

impl MeterClock {
    /// 今を起点にした時計。
    ///
    /// # 契約
    /// - 後: 今を起点にした時計 @test(the_meter_clock_moves_forward)
    #[must_use]
    pub fn new() -> MeterClock {
        MeterClock(std::time::Instant::now())
    }
}

impl Default for MeterClock {
    fn default() -> MeterClock {
        MeterClock::new()
    }
}

impl sake_meter::recorder::Clock for MeterClock {
    #[flux_rs::spec(fn(&mut Self) -> u64)]
    fn now_ns(&mut self) -> u64 {
        u64::clamped(self.0.elapsed().as_nanos())
    }
}

/// 実行ファイル `exe` と、同じディレクトリの DLL を読む。
///
/// # Errors
///
/// 実行ファイル、ディレクトリ、DLL のどれかを読めなければ、そのパスと理由。
///
/// # 契約
/// - 拒む: 実行ファイル、ディレクトリ、DLL のどれかを読めなければ、そのパスと理由の文 @test(a_program_is_read_with_the_dlls_beside_it)
/// - 後: 実行ファイルの中身とファイルの名前、同じディレクトリの拡張子が .dll (大文字小文字を区別しない) のファイルの名前と中身を名前の順に @test(a_program_is_read_with_the_dlls_beside_it)
/// - 失敗: 何も変えない @test(a_program_is_read_with_the_dlls_beside_it)
pub fn read_program(exe: &Path) -> Result<ProgramFiles, String> {
    let image = fs::read(exe).map_err(|error| format!("{}: {error}", exe.display()))?;
    let dir = exe.parent().map_or_default(PathBuf::from);
    let dir = if dir.as_os_str().is_empty() { PathBuf::from(".") } else { dir };
    let entries = fs::read_dir(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let mut libraries = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.to_ascii_lowercase().ends_with(".dll") && entry.path().is_file() {
            let bytes = fs::read(entry.path()).map_err(|error| format!("{}: {error}", entry.path().display()))?;
            libraries.push((name, std::rc::Rc::from(bytes)));
        }
    }
    libraries.sort();
    let file = exe.file_name().map_or_default(|name| name.to_string_lossy().into_owned());
    Ok(ProgramFiles { image, libraries, file, fonts: Vec::new() })
}

/// ディレクトリ `dir` の機械のフォントのファイル (拡張子 .ttc・.ttf・.fon、大文字と小文字は区別しない) を読む。
///
/// # Errors
///
/// ディレクトリかファイルを読めないか、フォントのファイルが一つも無ければ、そのパスと理由。
///
/// # 契約
/// - 拒む: ディレクトリかフォントのファイルを読めないか、フォントのファイルが一つも無ければ、そのパスと理由の文 @test(machine_fonts_are_read_from_their_directory)
/// - 後: 拡張子が .ttc か .ttf か .fon (大文字小文字を区別しない) のファイルの名前と中身を名前の順に @test(machine_fonts_are_read_from_their_directory)
/// - 失敗: 何も変えない @test(machine_fonts_are_read_from_their_directory)
pub fn read_fonts(dir: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let entries = fs::read_dir(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let mut fonts = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let font = entry.path().extension().is_some_and(|extension| ["ttc", "ttf", "fon"].iter().any(|known| extension.eq_ignore_ascii_case(known)));
        if font && entry.path().is_file() {
            let bytes = fs::read(entry.path()).map_err(|error| format!("{}: {error}", entry.path().display()))?;
            fonts.push((name, bytes));
        }
    }
    if fonts.is_empty() {
        return Err(format!("{}: フォントのファイル (.ttc・.ttf・.fon) が無い", dir.display()));
    }
    fonts.sort();
    Ok(fonts)
}
