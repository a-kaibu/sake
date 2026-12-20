//! 機械のフォント (Windows の C:\Windows\Fonts と同じファイル) を target/fonts から読む。

/// 機械のフォントのファイル: 名前と Windows 実機 (808、日本語) の C:\Windows\Fonts のファイルの SHA-256。
/// リポジトリには入れず、scripts/ci/fonts.sh が target/fonts に置く。
pub const MACHINE_FONTS: [(&str, [u8; 32]); 1] = [(
    "msgothic.ttc",
    [
        0x4b, 0xde, 0x3e, 0x63, 0x92, 0xb9, 0x69, 0x10, 0xfb, 0x59, 0x09, 0x4c, 0x6c, 0x1a, 0x4d, 0xbf, 0xae, 0x18, 0xfe, 0xe7, 0x8d, 0x0b, 0xf1, 0x3d, 0xc3,
        0x06, 0x16, 0x83, 0x7c, 0x4f, 0x95, 0xdb,
    ],
)];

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
            return Err(format!("{} の SHA-256 が Windows 実機のものと違う。scripts/ci/fonts.sh で置き直す", path.display()));
        }
        fonts.push((name, bytes));
    }
    Ok(fonts)
}
