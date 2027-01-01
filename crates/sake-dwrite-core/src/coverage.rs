//! 機械に無い書体のファイルが持つ文字。Windows の IDWriteFont::HasCharacter を全ての文字について測った表で答える。

use crate::fonts::Look;
use crate::groups::within;

include!(concat!(env!("OUT_DIR"), "/dwcover_table.rs"));

/// 書体 `look` のファイルが `point` を持つか。測っていない書体なら `None`。
///
/// # 契約
/// - 後: ファイルの名前 (大文字と小文字を区別しない) と実体の番号が同じ書体の、測った範囲に入れば真 @test(tests::every_font_of_a_partly_placed_family_is_placed_or_measured) @test(sake::guests dwyugo::the_default_host_matches_windows)
pub(crate) fn measured(look: Look, point: u32) -> Option<bool> {
    let name = look.row.path.rsplit('\\').next()?;
    let (_, _, edges) = FACES.iter().find(|(file, index, _)| *index == look.row.index && file.eq_ignore_ascii_case(name))?;
    Some(within(edges, point))
}

#[cfg(test)]
mod tests;
