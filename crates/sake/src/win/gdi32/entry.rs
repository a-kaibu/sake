//! 描く色の、色表のある面での番号。描き方と面のビット数で選ぶ規則が違う (docs/measured/gdi32.md)。

use super::surface::{Depth, Quad, Rgb, to_raw};
use crate::win::cases::Gdi32Case;

#[cfg(kani)]
mod proofs;

/// 直の色 (16・24・32 ビット) の面の画素の色 `color` を、8 ビットの面へ写した番号。
///
/// GDI は色を 5-5-5 のます (各色の上の 5 ビット) に分け、ますごとに一つの番号を使う (guest/dibnear.golden)。
///
/// # 契約
/// - 拒む: 同じますの色が色表に無ければ `None` (GDI の番号は周りのますから広がる順で決まる)
/// - 後: 同じますの色表の色のうち、ますの真ん中 (下の 3 ビットが 4) に最も近いものの番号で、同じなら前の番号 @kani(gdi_cell_index) @test(sake::guests dibnear::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(Rgb, &[Quad]) -> Option<u32>)]
fn cell_index(color: Rgb, palette: &[Quad]) -> Option<u32> {
    let cell = |rgb: Rgb| [rgb.red & 0xF8, rgb.green & 0xF8, rgb.blue & 0xF8];
    let wanted = cell(color);
    let middle = Rgb { red: wanted[0] | 4, green: wanted[1] | 4, blue: wanted[2] | 4 };
    let mut best: Option<(u32, usize)> = None;
    for (index, quad) in palette.iter().enumerate() {
        if cell(quad.rgb()) == wanted {
            let distance = middle.distance(quad.rgb());
            if best.is_none_or(|(least, _)| distance < least) {
                best = Some((distance, index));
            }
        }
    }
    u32::try_from(best?.1).ok()
}

/// 形式 `from` の面の画素の色 `color` の、`depth` の生の画素。
///
/// # 契約
/// - 拒む: 色表の形式で色表が空か、直の色から 8 ビットの面へ写す色が [`cell_index`] の拒む色なら、その理由
/// - 後: 直の色から 8 ビットの面へは [`cell_index`] の番号、他は [`to_raw`] の値 @test(sake::guests dibnear::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Rgb, Depth, Depth, &[Quad]) -> Result<u32, Gdi32Case>)]
pub(super) fn transferred(color: Rgb, from: Depth, depth: Depth, palette: &[Quad]) -> Result<u32, Gdi32Case> {
    if palette.is_empty() && depth.masks().is_none() {
        return Err(Gdi32Case::DibEmptyColorTable);
    }
    if depth == Depth::Indexed8 && from.masks().is_some() {
        return cell_index(color, palette).ok_or(Gdi32Case::DirectColorOffTable);
    }
    to_raw(color, depth, palette).ok_or(Gdi32Case::DibEmptyColorTable)
}

/// ブラシ・ペン・文字の一色 `color` の、`depth` の生の画素。
///
/// 2 色の面では、GDI は一色を近い色へ寄せず、色表にちょうどある色か、白 (白に近い方の番号)、その他 (もう一方の番号) にする
/// (guest/dibnear.golden の solid)。
///
/// # 契約
/// - 拒む: 色表の形式で色表が空なら `None`
/// - 後: 2 色の面は上の規則の番号で、同じ色が二つあれば前の番号。他は [`to_raw`] の値 @kani(gdi_solid_in_two_colors) @test(sake::guests dibnear::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Rgb, Depth, &[Quad]) -> Option<u32>)]
pub(super) fn solid_raw(color: Rgb, depth: Depth, palette: &[Quad]) -> Option<u32> {
    if depth != Depth::Indexed1 {
        return to_raw(color, depth, palette);
    }
    let white = super::device::WHITE.nearest(palette)?;
    if let Some(exact) = palette.iter().position(|quad| quad.rgb() == color) {
        return u32::try_from(exact).ok();
    }
    Some(if color == super::device::WHITE { white } else { white ^ 1 })
}

/// 網かけのブラシの線の色 `fore` と背景の色 `back` の、`depth` の生の画素 (線、背景の順)。
///
/// 2 色の面では背景だけを近い色へ寄せ、線は、色が背景と違えば必ずもう一方の番号にする (黒い線が白くなることもある。
/// guest/dibdither.golden の inks)。
///
/// # 契約
/// - 拒む: 色表の形式で色表が空なら `None`
/// - 後: 2 色の面は上の規則の番号、他は [`to_raw`] の値 @kani(gdi_hatch_in_two_colors) @test(sake::guests dibdither::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Rgb, Rgb, Depth, &[Quad]) -> Option<[u32; 2]>)]
pub(super) fn hatch_raw(fore: Rgb, back: Rgb, depth: Depth, palette: &[Quad]) -> Option<[u32; 2]> {
    let ground = to_raw(back, depth, palette)?;
    if depth != Depth::Indexed1 {
        return Some([to_raw(fore, depth, palette)?, ground]);
    }
    Some([if fore == back { ground } else { ground ^ 1 }, ground])
}
