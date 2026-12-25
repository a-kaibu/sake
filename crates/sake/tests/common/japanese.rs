//! 一覧のゲストを機械のフォントと既定の ANSI コードページ 932 で動かし、日本語版 Windows 実機の出力 (guest/<名前>.ja-golden) と比べる
//! (guests.rs・wizard.rs が使う。どちらも common/scenario.rs を `scenario` として持つ)。

use crate::{machine_fonts, scenario};

/// 一覧の `name` のゲストを、CI の Windows 実機と同じ実行ファイルの名前と機械のフォントと既定の ANSI コードページ 932 で動かし、日本語版
/// Windows 実機の標準出力 (guest/<名前>.ja-golden) と比べる。
pub fn matches_japanese_windows(name: &str) -> Result<(), String> {
    japanese(name, |program, golden, guest| scenario::matches_windows(program, golden, guest.exit, sake_host_fake::Behavior::default()))
}

/// 一覧の `name` のゲストのプログラムと日本語版 Windows 実機の出力を `compare` に渡す。
pub fn japanese(name: &str, compare: impl Fn(sake::run::Program<'_>, sake_testkit::JapaneseGolden, &sake_testkit::Guest) -> Result<(), String>) -> Result<(), String> {
    let guest = sake_testkit::GUESTS.iter().find(|guest| guest.name == name).ok_or("一覧に無いゲスト")?;
    let (_, golden) = sake_testkit::JAPANESE_GOLDENS.iter().find(|(guest, _)| *guest == name).ok_or("ja-golden が無い")?;
    let file = sake::run::ExeName::new(guest.file).ok_or("実行ファイルの名前")?;
    machine_fonts::with_machine_fonts(|fonts| compare(sake::run::Program::exe(guest.exe).named(file).with_fonts(fonts), *golden, guest))
}
