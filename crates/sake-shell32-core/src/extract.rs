//! `ExtractIconA` がファイルの中身から決めること (guest/exticon.golden・guest/iconnumbers.golden)。

pub mod calls;
pub mod icons;

/// ファイルの中身の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Content {
    /// アイコンの無い中身。
    Plain,
    /// 実行ファイル (PE か NE の印がある)。
    Executable,
    /// 絵 (アイコン・カーソル・ビットマップ・RIFF の印がある)。
    Picture,
}

/// アイコンのファイル、カーソルのファイル、ビットマップ、RIFF の先頭。
const PICTURES: [&[u8]; 4] = [&[0, 0, 1, 0], &[0, 0, 2, 0], b"BM", b"RIFF"];

/// ファイルの中身 `file` の種類。
///
/// # 契約
/// - 後: "MZ" で始まり、位置 0x3C の指す所に "PE\0\0" か "NE" があれば実行ファイル、[`PICTURES`] の先頭なら絵、他はアイコンの無い
///   中身 (空・文章・"MZ" だけは Windows でもアイコンが無い) @test(tests::only_the_marks_make_a_file_special)
#[must_use]
pub fn content(file: &[u8]) -> Content {
    if file.starts_with(b"MZ") && header(file).is_some_and(|at| at.starts_with(b"PE\0\0") || at.starts_with(b"NE")) {
        return Content::Executable;
    }
    for start in PICTURES {
        if file.starts_with(start) {
            return Content::Picture;
        }
    }
    Content::Plain
}

/// 位置 0x3C の指す所からの中身。
fn header(file: &[u8]) -> Option<&[u8]> {
    let at: [u8; 4] = file.get(0x3C..0x40)?.try_into().ok()?;
    file.get(usize::try_from(u32::from_le_bytes(at)).ok()?..)
}

#[cfg(test)]
mod tests;
