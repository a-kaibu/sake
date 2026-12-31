//! 描く先の画素に、筆や絵を被せて書く。

use super::*;

use sake_gdiplus_rules::paint::area::Reach;

use crate::cases::GdiplusCase;
use crate::paint::canvas::Opened;

/// 描く先 `canvas` の `reach` の所を、筆 `brush` で塗った結果。
///
/// # 契約
/// - 後: 塗る所があれば [`Ink::of`] の色で [`cover_ink`] の答え @test(sake::guests gdipfill::the_default_host_matches_windows)
pub(super) fn cover_with(state: &mut State<'_>, canvas: &Canvas, brush: &Brush, reach: Reach) -> Result<Drawn, Halt> {
    let held = &canvas.held;
    // 塗る所が無ければ筆の色は決めない
    let ink = match reach {
        Reach::Touches(_) => Ink::of(state.image.sheets, brush, (held.origin, matches!(held.quality, 2 | 3), held.page.dots()))?,
        Reach::TooLarge | Reach::Outside => Ink::Void,
    };
    // 道のグラデーションの筆は、世界の変換の無い形を測った。
    if matches!(ink, Ink::Radial(_) | Ink::Gouraud(_)) && !held.placing().is_identity() {
        return Err(Halt::Refused(GdiplusCase::PathGradientFill.into()));
    }
    // 画素の中心をずらす描き込みは一色の筆を測った。
    if held.shifted() && !matches!(ink, Ink::Even(_) | Ink::Void) {
        return Err(Halt::Refused(GdiplusCase::ShiftedPixels.into()));
    }
    cover_ink(state, canvas, &ink, reach)
}

/// 色 `ink` で、描く先 `canvas` の `reach` の所を塗る。
///
/// # 契約
/// - 拒む: SourceCopy で光の強さで混ぜるか 16 ビットずつの色の絵への描き込みなら `UnmeasuredCopy`、画素に触れられなければ access violation
/// - 後: `reach` が大きすぎると言えば ValueOverflow、絵に触れなければ Ok で何もしない。触れて、絵を貸し出していれば GenericError、筆の色を決められなければ塗る画素の無い塗りをして GenericError、他は塗って Ok @test(sake::guests gdipfill::the_default_host_matches_windows) @test(sake::guests gdipdi::the_default_host_matches_windows)
pub(super) fn cover_ink(state: &mut State<'_>, canvas: &Canvas, ink: &Ink, reach: Reach) -> Result<Drawn, Halt> {
    let cover = match reach {
        Reach::TooLarge => return Ok(Drawn::Done(Status::ValueOverflow)),
        Reach::Outside => return Ok(Drawn::Done(Status::Ok)),
        Reach::Touches(cover) => cover,
    };
    let held = &canvas.held;
    let gamma = matches!(held.quality, 2 | 3);
    let compose = Compose::of(held.mode);
    let (plane, palette, mut store) = match open(state, canvas)? {
        Opened::Ready(plane, palette, store) => (plane, palette, store),
        Opened::Stopped(drawn) => return Ok(drawn),
    };
    if compose == Compose::Copy && (gamma || deep(plane.format) == Deep::Wide) {
        return Err(Halt::Refused(GdiplusCase::UnmeasuredCopy.into()));
    }
    let flat = matches!(ink, Ink::Even(_)) && !matches!(cover, Some(Cover::Shape(_)));
    let scatter = if flat { [0, 0] } else { held.origin };
    let (cover, done) = if matches!(ink, Ink::Void) { (None, Status::GenericError) } else { (cover, Status::Ok) };
    let mut fill = Fill { plane, cover, ink, gamma, scatter, compose, clip: [0..0, 0..0] };
    let mut mixer = Mixer::new(plane.format, gamma, &palette).composing(compose);
    for [columns, lines] in &canvas.areas() {
        fill.clip = [columns.start..columns.end, lines.start..lines.end];
        fill.run(&mut state.image.guest, &mut store, &mut mixer)?;
    }
    close(state, store)?;
    Ok(Drawn::Done(done))
}
