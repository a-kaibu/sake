//! 描く先の画素に、筆や絵を被せて書く。

use super::*;

/// 描く先 `canvas` の `reach` の所を、筆 `brush` で塗る。
///
/// # 契約
/// - 拒む: [`sheet::sole_sheet`] と [`Ink::of`] の拒むもの、kome の失敗なら `End`
/// - 後: `reach` が大きすぎると言えば ValueOverflow、絵に触れなければ Ok で何もしない。触れて、絵を貸し出していれば GenericError、筆の色を決められなければ塗る画素の無い塗りをして GenericError、他は塗って Ok。画素に触れられなければ access violation の答え @test(sake::guests gdipfill::the_default_host_matches_windows) @test(sake::guests gdiptile::the_default_host_matches_windows) @test(sake::guests gdipdraw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, &Canvas, &Brush, Reach) -> Result<Reply, End>)]
pub(super) fn paint(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, canvas: &Canvas, brush: &Brush, reach: Reach) -> Result<Reply, End> {
    Ok(match cover_with(ctx, api, canvas, brush, reach)? {
        Ok(status) => status.reply(),
        Err(raised) => raised,
    })
}

/// 描く先 `canvas` の `reach` の所を、筆 `brush` で塗った状態。
///
/// # 契約
/// - 拒む: [`sheet::open_sheet`] と [`Ink::of`] の拒むもの、kome の失敗なら `End`
/// - 後: [`paint`] の状態。絵を貸し出しているか画素に触れられなければその答え @test(sake::guests gdipfill::the_default_host_matches_windows)
pub(super) fn cover_with(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, canvas: &Canvas, brush: &Brush, reach: Reach) -> Result<Result<Status, Reply>, End> {
    let held = &canvas.held;
    // 塗る所が無ければ筆の色は決めない
    let ink = match reach {
        Reach::Touches(_) => Ink::of(ctx, api, brush, (held.origin, matches!(held.quality, 2 | 3), held.page.dots()))?,
        Reach::TooLarge | Reach::Outside => Ink::Void,
    };
    cover_ink(ctx, api, canvas, &ink, reach)
}

/// 色 `ink` で、描く先 `canvas` の `reach` の所を塗る。
///
/// # 契約
/// - 拒む: [`open`] の拒むもの、SourceCopy で光の強さで混ぜるか 16 ビットずつの色の絵への描き込みなら `UnmeasuredCopy`
/// - 後: 塗った状態。画素に触れられなければ access violation の答え @test(sake::guests gdipfill::the_default_host_matches_windows) @test(sake::guests gdipdi::the_default_host_matches_windows)
pub(super) fn cover_ink(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, canvas: &Canvas, ink: &Ink, reach: Reach) -> Result<Result<Status, Reply>, End> {
    let cover = match reach {
        Reach::TooLarge => return Ok(Ok(Status::ValueOverflow)),
        Reach::Outside => return Ok(Ok(Status::Ok)),
        Reach::Touches(cover) => cover,
    };
    let held = &canvas.held;
    let gamma = matches!(held.quality, 2 | 3);
    let compose = Compose::of(held.mode);
    let (plane, palette, mut store) = match open(ctx, api, canvas)? {
        Ok(open) => open,
        Err(reply) => return Ok(Err(reply)),
    };
    if compose == Compose::Copy && (gamma || deep(plane.format) == Deep::Wide) {
        return Err(unsupported(api, GdiplusCase::UnmeasuredCopy));
    }
    let flat = matches!(ink, Ink::Even(_)) && !matches!(cover, Some(Cover::Shape(_)));
    let scatter = if flat { [0, 0] } else { held.origin };
    let (cover, done) = if matches!(ink, Ink::Void) { (None, Status::GenericError) } else { (cover, Status::Ok) };
    let areas = canvas.areas();
    let mut fill = Fill { plane, cover, ink, gamma, scatter, compose, clip: [0..0, 0..0] };
    let mut mixer = Mixer::new(plane.format, gamma, &palette).composing(compose);
    let painted = abi::batch(ctx.process(), ctx.env(), |memory| {
        for [columns, lines] in &areas {
            fill.clip = [columns.start..columns.end, lines.start..lines.end];
            fill.run(memory, &mut store, &mut mixer)?;
        }
        Ok(())
    })?;
    if let Err(raised) = ctx.or_raise(painted) {
        return Ok(Err(raised));
    }
    close(ctx, api, store)?;
    Ok(Ok(done))
}
