//! 機械のフォントの中身の SHA-256。
//!
//! 機械のフォント (数十 MB) は実行の間変わらないので、値は実行ごとに一度だけ取る。中身の SHA-256 を取る関数はこの中だけに置き、
//! 保存のたびに取り直せないようにする。

use sake_font::sysface::{FontFile, MachineFonts};
use sha2::{Digest, Sha256};

use super::Unopened;
use crate::run::MachineFont;

/// 中身の SHA-256。
fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// 一つの実行の機械のフォントの、ファイルの名前と中身の SHA-256。取るまでは無い。
#[derive(Debug, Default)]
pub(in crate::run) struct FontDigests(Option<Vec<(String, [u8; 32])>>);

impl FontDigests {
    /// 渡されたフォントと突き合わせ済みの値。
    pub(super) const fn known(digests: Vec<(String, [u8; 32])>) -> FontDigests {
        FontDigests(Some(digests))
    }

    /// 実行の機械のフォント `fonts` の値。
    ///
    /// # 契約
    /// - 後: 最初の呼び出しで取った値 @test(a_font_is_read_once)
    pub(super) fn of(&mut self, fonts: &[FontFile]) -> Vec<(String, [u8; 32])> {
        self.0.get_or_insert_with(|| fonts.iter().filter_map(|font| Some((font.machine.clone()?, digest(&font.bytes)))).collect()).clone()
    }
}

/// 渡された機械のフォント `fonts` のうち、保存が使うもの `wanted`。
pub(super) fn supplied(wanted: &[(String, [u8; 32])], fonts: &[MachineFont<'_>]) -> Result<MachineFonts, Unopened> {
    let files = crate::win::gui::machine_fonts(fonts).map_err(Unopened::Fonts)?;
    for (name, sum) in wanted {
        if !files.iter().any(|file| file.machine.as_ref() == Some(name) && digest(&file.bytes) == *sum) {
            return Err(Unopened::Font(name.clone()));
        }
    }
    Ok(MachineFonts(files))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn font(bytes: &[u8]) -> FontFile {
        FontFile { machine: Some("a.ttf".to_owned()), faces: Vec::new(), strikes: Vec::new(), bytes: bytes.into() }
    }

    /// 二度目は中身を読まない (違う中身を渡しても、最初の値のまま)。
    #[test]
    fn a_font_is_read_once() {
        let mut digests = FontDigests::default();
        let first = digests.of(&[font(b"first")]);
        assert_eq!(first, [("a.ttf".to_owned(), digest(b"first"))]);
        assert_eq!(digests.of(&[font(b"second")]), first);
    }
}
