//! 機械のフォント (日本語版 Windows の C:\Windows\Fonts のファイル) を target/fonts から読む。

use sake_guestbuild::fonts::MACHINE_FONTS;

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
/// ファイルが無いか SHA-256 が違えば、`sake-ci fonts` を動かすよう求める文。
pub fn machine_fonts() -> Result<Vec<(&'static str, Vec<u8>)>, String> {
    use sha2::{Digest, Sha256};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fonts");
    let mut fonts = Vec::new();
    for (name, _, sum) in MACHINE_FONTS {
        let path = dir.join(name);
        let bytes = std::fs::read(&path).map_err(|error| format!("{} を読めない ({error})。`cargo run -p sake-ci fonts` で置く", path.display()))?;
        if Sha256::digest(&bytes).as_slice() != sum {
            return Err(format!("{} の SHA-256 が決めた値と違う。`cargo run -p sake-ci fonts` で置き直す", path.display()));
        }
        fonts.push((name, bytes));
    }
    Ok(fonts)
}
