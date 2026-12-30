//! 工場がビットマップを作る方法。

use super::*;

/// IWICImagingFactory::CreateBitmapFromSource。
///
/// # 契約
/// - 拒む: 工場でない物と、WIC の物でない源なら `End`。出力先に書けなければ access violation
/// - 後: 源か出力先の NULL と 3 以上の `option` は E_INVALIDARG。0 はビットマップの源ならその物に参照を足して返し、他の源なら毎回源を読むビットマップ、1 は初めて使うときに全て写すビットマップ、2 は今写したビットマップを作る @test(sake::guests wicwrap::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, ComObject, EnumNumber, Va)) -> Result<Reply, End>)]
pub(super) fn create_bitmap_from_source(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, under, option, out): (ComObject, ComObject, EnumNumber, Va)) -> Result<Reply, End> {
    // ゲストの作った源は、源に聞きながら作る。ゲストの作った源を読むビットマップは、0 の作り方ではそのまま返す。
    let itself = option.0 == 0 && matches!(ctx.dll().objects.kind_ref(under.0), Some(Object::Bitmap(_)));
    if !itself && guest_source(ctx, under.0) {
        const API: &str = "IWICImagingFactory::CreateBitmapFromSource";
        let checked = factory(ctx, API, this.0).and(given(out));
        return match checked.and_then(|()| create::start(ctx, under.0, out, create::Part::Whole(option.0))) {
            Ok(reply) => Ok(reply),
            Err(halt) => settled(Err(halt)),
        };
    }
    settled(from_source(ctx, this.0, under.0, option.0, out))
}

/// [`create_bitmap_from_source`] の中身。
///
/// # 契約
/// - 拒む: [`create_bitmap_from_source`] の拒むもの
/// - 後: 出力先にビットマップ @test(sake::guests wicwrap::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, u32, u32, Va) -> Result<(), Halt>)]
pub(super) fn from_source(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, under: u32, option: u32, out: Va) -> Result<(), Halt> {
    const API: &str = "IWICImagingFactory::CreateBitmapFromSource";
    factory(ctx, API, this)?;
    given(out)?;
    given(Va::new(under))?;
    if option > 2 {
        return Err(Refusal::InvalidArgument.into());
    }
    // ビットマップは 0 の作り方ならそのまま返す。
    if option == 0 && matches!(ctx.dll().objects.kind_ref(under), Some(Object::Bitmap(_))) {
        retain(ctx, API, under)?;
        return write(ctx, out, &under.to_le_bytes());
    }
    let facts = source::outside(ctx, API, under)?;
    if option == 2 {
        let copy = bitmap::copied(ctx, API, under, facts.size.full())?;
        return hand_out(ctx, Object::Bitmap(copy), out);
    }
    let (palette, pixels) = if option == 0 { (bitmap::carried(ctx, API, under)?, Pixels::View(under)) } else { (None, Pixels::Pending(under)) };
    retain(ctx, API, under)?;
    hand_out(ctx, Object::Bitmap(Bitmap { size: facts.size, format: facts.format, resolution: facts.resolution, palette, locks: Locks::Free, pixels }), out)
}

/// IWICImagingFactory::CreateBitmapFromSourceRect。
///
/// # 契約
/// - 拒む: 工場でない物と、WIC の物でない源なら `End`。出力先に書けなければ access violation
/// - 後: 源か出力先の NULL は E_INVALIDARG、範囲の拒みは [`sake_windowscodecs_core::rect::cut`]。他は源に切り詰めた矩形を今写したビットマップを作る @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows) @kani(wic_ranges_are_cut)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, ComObject, Pixel, Pixel, Span, Span, Va)) -> Result<Reply, End>)]
pub(super) fn create_bitmap_from_source_rect(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, under, x, y, width, height, out): (ComObject, ComObject, Pixel, Pixel, Span, Span, Va)) -> Result<Reply, End> {
    const API: &str = "IWICImagingFactory::CreateBitmapFromSourceRect";
    if guest_source(ctx, under.0) {
        let part = create::Part::Cut { x: x.0, y: y.0, width: width.0, height: height.0 };
        return match factory(ctx, API, this.0).and(given(out)).and_then(|()| create::start(ctx, under.0, out, part)) {
            Ok(reply) => Ok(reply),
            Err(halt) => settled(Err(halt)),
        };
    }
    settled(factory(ctx, API, this.0).and(given(out)).and(given(Va::new(under.0))).and_then(|()| {
        let whole = source::outside(ctx, API, under.0)?.size;
        let (x, width) = cut(Wish { start: x.0, count: width.0 }, whole.width)?;
        let (y, height) = cut(Wish { start: y.0, count: height.0 }, whole.height)?;
        let copy = bitmap::copied(ctx, API, under.0, Rect { x, y, size: Size { width, height } })?;
        hand_out(ctx, Object::Bitmap(copy), out)
    }))
}
