//! 機械のフォント (日本語版 Windows の C:\Windows\Fonts のファイル) を target/fonts から読む。

/// 機械のフォントのファイル: 名前と、Microsoft の配布元のファイルの SHA-256。msgothic.ttc は Windows 実機 (808、日本語) の
/// C:\Windows\Fonts のものと同じ、meiryo.ttc は寸法・輪郭・命令・送り幅の表が実機のものと同じ。
/// リポジトリには入れず、scripts/ci/fonts.sh が target/fonts に置く。
pub const MACHINE_FONTS: [(&str, [u8; 32]); 2] = [
    ("msgothic.ttc", [
        0x4b, 0xde, 0x3e, 0x63, 0x92, 0xb9, 0x69, 0x10, 0xfb, 0x59, 0x09, 0x4c, 0x6c, 0x1a, 0x4d, 0xbf, 0xae, 0x18, 0xfe, 0xe7, 0x8d, 0x0b, 0xf1, 0x3d, 0xc3,
        0x06, 0x16, 0x83, 0x7c, 0x4f, 0x95, 0xdb,
    ]),
    ("meiryo.ttc", [
        0x45, 0x7b, 0x30, 0x6f, 0x71, 0x9a, 0x00, 0x2f, 0x1d, 0x03, 0x7b, 0x2a, 0x39, 0x42, 0xf2, 0xab, 0xfa, 0x8a, 0x55, 0xd7, 0xbb,
        0x10, 0x9b, 0xf8, 0x95, 0x03, 0x41, 0xa3, 0x12, 0x9a, 0xdb, 0x46,
    ]),
];

/// 機械のフォント `name` の中身。
///
/// # Errors
/// [`machine_fonts`] の失敗か、[`MACHINE_FONTS`] に無い名前なら、その文。
pub fn machine_font(name: &str) -> Result<Vec<u8>, String> {
    machine_fonts()?.into_iter().find(|font| font.0 == name).map(|(_, bytes)| bytes).ok_or_else(|| format!("{name} は機械のフォントでない"))
}

/// 機械のフォントのファイルを target/fonts から読む (名前と中身、[`MACHINE_FONTS`] の順)。
///
/// # Errors
/// ファイルが無いか SHA-256 が違えば、scripts/ci/fonts.sh を動かすよう求める文。
pub fn machine_fonts() -> Result<Vec<(&'static str, Vec<u8>)>, String> {
    use sha2::{Digest, Sha256};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fonts");
    let mut fonts = Vec::new();
    for (name, sum) in MACHINE_FONTS {
        let path = dir.join(name);
        let bytes = std::fs::read(&path).map_err(|error| format!("{} を読めない ({error})。scripts/ci/fonts.sh で置く", path.display()))?;
        if Sha256::digest(&bytes).as_slice() != sum {
            return Err(format!("{} の SHA-256 が決めた値と違う。scripts/ci/fonts.sh で置き直す", path.display()));
        }
        fonts.push((name, bytes));
    }
    Ok(fonts)
}
