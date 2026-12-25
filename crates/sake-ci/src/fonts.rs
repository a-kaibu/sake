//! 機械のフォント (日本語版 Windows の C:\Windows\Fonts のファイル。[`MACHINE_FONTS`]) を target/fonts に置く。
//!
//! 取り寄せた書庫と中のファイルの SHA-256 が決めた値と違えば、置かずに止まる。

use std::fs;
use std::path::Path;
use std::process::Command;

use sake_guestbuild::fonts::{FOLDER, MACHINE_FONTS};
use sake_guestbuild::tool::{at, fresh, output, remove};
use sha2::{Digest as _, Sha256};

/// Microsoft の配布元の書庫と、フォントの取り出し方。
struct Archive {
    url: &'static str,
    sum: [u8; 32],
    /// 書庫の中の書庫。
    inner: Option<&'static str>,
    /// 書庫の中のフォントの置き場。
    folder: &'static str,
    /// 取り出すフォントの名前の終わり。
    kind: &'static str,
}

/// 日本語の補助フォント (Windows 11 24H2 の Language.Fonts.Jpan)。
const OUTLINES: Archive = Archive {
    url: "http://dl.delivery.mp.microsoft.com/filestreamingservice/files/b5fb27f5-98b9-45a0-ab13-76b7104c9bc4/public/Microsoft-Windows-LanguageFeatures-Fonts-Jpan-Package~31bf3856ad364e35~amd64~~_0d7d4f813bd170b05318a1deea2e988fbf83c294.cab",
    sum: [
        0x5b, 0x67, 0x6a, 0xed, 0xbd, 0xf5, 0x02, 0x77, 0xab, 0x09, 0x2a, 0x59, 0xc4, 0x7e, 0xd9, 0x7b,
        0xa2, 0xda, 0x08, 0x5c, 0xf2, 0xfe, 0x67, 0x9d, 0xa6, 0x25, 0xbf, 0x18, 0xc0, 0xa3, 0x10, 0x3c,
    ],
    inner: None,
    folder: "",
    kind: ".ttc",
};
/// 点の文字のフォント: Windows PE のアドオン (Windows 11 の ADK) の winpe.wim。書庫は 300 MB ある。
const DOTS: Archive = Archive {
    url: "https://download.microsoft.com/download/17ac4263-5816-4f1b-8131-87c4d5a3331f/adkwinpeaddons/Installers/8686aa39453398c3a04c1edaac29ca7a.cab",
    sum: [
        0x8d, 0x05, 0xc6, 0x77, 0xd1, 0x51, 0x40, 0x0f, 0x8b, 0x96, 0x78, 0x1c, 0x1e, 0x6f, 0xcf, 0xe8,
        0x73, 0x5f, 0x71, 0xfc, 0xc5, 0xbd, 0xa4, 0xaf, 0xea, 0x08, 0x6a, 0xa1, 0xe1, 0xb0, 0xb7, 0xa1,
    ],
    inner: Some("fil5f72e8ecdc1570b7c59ebb89c3be8355"),
    folder: "Windows/Fonts/",
    kind: ".fon",
};

/// ファイル `path` の SHA-256 が `sum` か (無ければ偽)。
fn is(path: &Path, sum: &[u8; 32]) -> Result<bool, String> {
    if !path.is_file() {
        return Ok(false);
    }
    Ok(Sha256::digest(fs::read(path).map_err(at(path))?).as_slice() == sum)
}

/// 7z で `archive` から `names` を `to` に取り出す (置き場の名前は捨てる)。
fn extract(archive: &Path, names: &[String], to: &Path) -> Result<(), String> {
    output(Command::new("7z").args(["e", "-y", "-r"]).arg(format!("-o{}", to.display())).arg(archive).args(names)).map(drop)
}

/// `archive` のフォントのうち、`folder` に揃っていないものがあれば、取り寄せて置く。
fn place(archive: &Archive, folder: &Path) -> Result<(), String> {
    let fonts: Vec<_> = MACHINE_FONTS.iter().filter(|(name, _)| name.ends_with(archive.kind)).collect();
    if fonts.iter().map(|(name, sum)| is(&folder.join(name), sum)).collect::<Result<Vec<_>, _>>()?.into_iter().all(|kept| kept) {
        return Ok(());
    }
    let work = folder.join(format!("part-{}", std::process::id()));
    fresh(&work)?;
    let mut from = work.join("archive.cab");
    output(Command::new("curl").args(["-fsSL", "--retry", "4", "-o"]).arg(&from).arg(archive.url))?;
    if !is(&from, &archive.sum)? {
        return Err(format!("取り寄せた書庫の SHA-256 が違う ({})", archive.url));
    }
    if let Some(inner) = archive.inner {
        extract(&from, &[inner.to_owned()], &work)?;
        from = work.join(inner);
    }
    extract(&from, &fonts.iter().map(|(name, _)| format!("{}{name}", archive.folder)).collect::<Vec<_>>(), &work)?;
    for (name, sum) in fonts {
        let made = work.join(name);
        if !is(&made, sum)? {
            return Err(format!("取り出した {name} の SHA-256 が違う"));
        }
        fs::rename(&made, folder.join(name)).map_err(at(&made))?;
    }
    remove(&work)
}

/// 機械のフォントを揃える。Windows は点の文字のフォントを元から持つので、`outlines` なら日本語の補助フォントだけ。
pub fn placed(outlines: bool) -> Result<bool, String> {
    let folder = Path::new(FOLDER);
    fs::create_dir_all(folder).map_err(at(folder))?;
    place(&OUTLINES, folder)?;
    if !outlines {
        place(&DOTS, folder)?;
    }
    Ok(true)
}
