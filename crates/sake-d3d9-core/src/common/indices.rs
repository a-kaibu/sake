//! インデックスの形式。

use sake_raster::shading::indices::Width;

/// D3DFORMAT の語 `format` の、インデックスの幅。
///
/// # 契約
/// - 拒む: インデックスの形式でなければ `None`
/// - 後: INDEX16 (101) か INDEX32 (102) の幅 @test(sake::guests d3d9copy::the_default_host_matches_windows) @kani(d3d9_index_widths)
///
/// 篩型で絞らない: 語はどの値でも (分けるだけ)
#[must_use]
pub const fn width(format: u32) -> Option<Width> {
    match format {
        101 => Some(Width::Short),
        102 => Some(Width::Long),
        _ => None,
    }
}
