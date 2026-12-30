//! `GdipMeasureCharacterRanges`。並べ方の字の範囲が占める所を、領域にする (guest/gdiprange.golden)。

use sake_gdiplus_rules::bounds::PerUnit;
use sake_gdiplus_rules::grid::first_pixel;
use sake_gdiplus_rules::ranges::Piece;
use sake_gdiplus_rules::region::Region;
use sake_vector::real::Real;

/// 行の長方形 `found` の領域。長さは画素で受けて、`dots` で描く先の単位に戻す。`clip` は画素の [左, 上, 右, 下]。
///
/// # 契約
/// - 後: 切り取らず、行の初めから始まる一つの長方形は、丸めない境。他は画素の境へ切り上げて切り取り、画素の無い長方形は含まない @test(sake::guests gdiprange::the_default_host_matches_windows)
pub(super) fn region(found: &[Piece], clip: Option<[i32; 4]>, dots: Real) -> Region {
    let unit = PerUnit(dots);
    let rect = |ends: [Real; 4]| unit.rect_of(ends);
    if let (None, [piece]) = (clip, found)
        && piece.leads
    {
        return Region::Rects(vec![rect(piece.ends)]);
    }
    let rects = found.iter().filter_map(|piece| {
        let [mut left, mut top, mut right, mut bottom] = piece.ends.map(first_pixel);
        if let Some([x0, y0, x1, y1]) = clip {
            (left, top, right, bottom) = (left.max(x0), top.max(y0), right.min(x1), bottom.min(y1));
        }
        (left < right && top < bottom).then(|| rect([left, top, right, bottom].map(Real::from_int)))
    });
    Region::Rects(rects.collect())
}
