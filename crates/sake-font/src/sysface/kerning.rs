//! 書体の詰め幅を書いた表。

use super::{Face, FontFile};
use crate::ttf::tables_at;

/// 詰め幅を書いた表と、字を置き換える表。
#[derive(Clone, Copy, Debug)]
pub struct Kerning<'a> {
    /// GPOS の表。
    pub gpos: Option<&'a [u8]>,
    /// GSUB の表。
    pub gsub: Option<&'a [u8]>,
    /// GDEF の表。
    pub gdef: Option<&'a [u8]>,
    /// 古い形の kern の表があるか。
    pub pairs: bool,
}

/// `dir` の位置の表の目録の書体の、詰め幅を書いた表。
///
/// # 契約
/// - 拒む: [`tables_at`] が読めなければ `None`
/// - 後: GPOS と GDEF の表と、kern の表があるか @test(kerning_tables_are_found_by_tag) @test(sake::guests uspshape::the_default_host_matches_windows)
#[must_use]
pub fn kerning_at(bytes: &[u8], dir: usize) -> Option<Kerning<'_>> {
    let tables = tables_at(bytes, dir)?;
    let table = |tag| tables.get(tag).map(|found| found.bytes);
    Some(Kerning { gpos: table(*b"GPOS"), gsub: table(*b"GSUB"), gdef: table(*b"GDEF"), pairs: tables.get(*b"kern").is_some() })
}

impl FontFile {
    /// 面 `face` の、詰め幅を書いた表。
    ///
    /// # 契約
    /// - 拒む: 表の目録を読めなければ `None`
    /// - 後: [`kerning_at`] の表 @test(sake::guests uspshape::the_default_host_matches_windows)
    #[must_use]
    pub fn kerning(&self, face: &Face) -> Option<Kerning<'_>> {
        kerning_at(&self.bytes, face.directory)
    }
}
