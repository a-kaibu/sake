//! 機械のフォント (日本語版 Windows の C:\Windows\Fonts のファイル) を target/fonts から読む。

use std::sync::OnceLock;

use sake_guestbuild::fonts::MACHINE_FONTS;
use sha2::{Digest, Sha256};

/// 読んだフォント ([`MACHINE_FONTS`] の順)。プロセスで初めて求めたときに一度だけ読んで確かめる。
static READ: [OnceLock<Result<Vec<u8>, String>>; MACHINE_FONTS.len()] = [const { OnceLock::new() }; MACHINE_FONTS.len()];

/// 機械のフォント `name` の中身。
///
/// # Errors
/// ファイルが無いか SHA-256 が違えば、`sake-ci fonts` を動かすよう求める文。[`MACHINE_FONTS`] に無い名前なら、その文。
pub fn machine_font(name: &str) -> Result<&'static [u8], String> {
    let listed = MACHINE_FONTS.iter().zip(&READ).find(|(font, _)| font.0 == name);
    let Some(((name, _, sum), read)) = listed else { return Err(format!("{name} は機械のフォントでない")) };
    read.get_or_init(|| checked(name, sum)).as_deref().map_err(Clone::clone)
}

/// 機械のフォントのファイルを target/fonts から読む (名前と中身、[`MACHINE_FONTS`] の順)。
///
/// # Errors
/// どれかのファイルで [`machine_font`] が失敗すれば、その文。
pub fn machine_fonts() -> Result<Vec<(&'static str, &'static [u8])>, String> {
    MACHINE_FONTS.iter().map(|(name, ..)| Ok((*name, machine_font(name)?))).collect()
}

/// target/fonts の `name` の中身。SHA-256 が `sum` と違えば断る。
fn checked(name: &str, sum: &[u8]) -> Result<Vec<u8>, String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fonts").join(name);
    let bytes = std::fs::read(&path).map_err(|error| format!("{} を読めない ({error})。`cargo run -p sake-ci fonts` で置く", path.display()))?;
    if Sha256::digest(&bytes).as_slice() != sum {
        return Err(format!("{} の SHA-256 が決めた値と違う。`cargo run -p sake-ci fonts` で置き直す", path.display()));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_font_is_read_once_and_shared() {
        let (one, all) = (machine_font("verdana.ttf").unwrap(), machine_fonts().unwrap());
        assert_eq!(all.len(), MACHINE_FONTS.len());
        let same = all.iter().find(|(name, _)| *name == "verdana.ttf").unwrap().1;
        assert!(std::ptr::eq(one, same));
    }

    #[test]
    fn unknown_missing_and_altered_fonts_are_refused() {
        assert!(machine_font("none.ttf").is_err());
        assert!(checked("none.ttf", &[0; 32]).is_err());
        assert!(checked("verdana.ttf", &[0; 32]).is_err());
    }
}
