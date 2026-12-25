//! 機械のフォントを添えてゲストを動かす。

/// 機械のフォント (Windows 実機の C:\Windows\Fonts と同じファイル、[`sake_testkit::machine_fonts`]) を渡して `run` を動かす。
pub fn with_machine_fonts<T>(run: impl FnOnce(&[sake::run::MachineFont<'_>]) -> Result<T, String>) -> Result<T, String> {
    let files = sake_testkit::machine_fonts()?;
    let fonts: Vec<sake::run::MachineFont<'_>> = files.iter().map(|(name, bytes)| sake::run::MachineFont { name, bytes }).collect();
    run(&fonts)
}
