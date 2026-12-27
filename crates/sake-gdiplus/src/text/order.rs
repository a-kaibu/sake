//! 呼び出しの引数を読んで、描く文章の条件にする。

use super::*;

/// 長さ `length` の文章 `text` を読む。
///
/// # 契約
/// - 拒む: 終わりの 0 が無ければ `OversizedText` の `End`
/// - 後: -1 なら 0 の前まで、他は `length` 単位。触れられなければ access violation の答え @test(sake::guests gdipmeas::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, Va, i32) -> Result<Result<Vec<u16>, Reply>, End>)]
pub(super) fn read_text(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, text: Va, length: i32) -> Result<Result<Vec<u16>, Reply>, End> {
    if length == TO_THE_END {
        let read = abi::read_wide(ctx.process(), ctx.env(), text, host_len(i32::MAX.cast_unsigned())).or_fault()?;
        return match ctx.or_raise(read) {
            Ok(Some(wide)) => Ok(Ok(wide.units().to_vec())),
            Ok(None) => Err(unsupported(api, GdiplusCase::OversizedText)),
            Err(reply) => Ok(Err(reply)),
        };
    }
    let bytes = host_len(utf16_bytes(length));
    let read = abi::read_vec(ctx.process(), ctx.env(), text, bytes).or_fault()?;
    Ok(ctx.or_raise(read).map(|bytes| bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect()))
}

/// 文章を置いた答えを `take` に渡す。空の文章では呼ばない。
///
/// # 契約
/// - 拒む: [`use_cells`] と [`face_in`] の拒むもの、測っていない文章と並べ方と、`take` の拒むものなら、その場合の `End`
/// - 後: 文章が空なら `None`。他は [`Text::summed`]、それが決めなければ [`Text::arranged`] の答えを渡した `take` の答え @test(sake::guests gdipsize::the_default_host_matches_windows) @test(sake::guests gdipmeas::the_default_host_matches_windows)。
///   起動してから初めて空でない文章を置くとき、[`Hint::system`] で滑らかさの既定の意味を決める @test(sake::guests gdipauto::the_default_host_matches_windows)
#[flux_rs::spec(fn<T, F>(&mut Ctx<Gdiplus>, &str, &Order, F) -> Result<Result<Option<T>, Status>, End>)]
pub(super) fn set_text<T, F: FnOnce(&Text<'_>, Size, Setting) -> Result<T, GdiplusCase>>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, order: &Order, take: F) -> Result<Result<Option<T>, Status>, End> {
    let Order { ref units, hint, font, ref format, dots, em, rect, .. } = *order;
    let cells = match use_cells(ctx, api, font.owner())? {
        Ok(cells) => cells,
        Err(status) => return Ok(Err(status)),
    };
    if units.is_empty() {
        return Ok(Ok(None));
    }
    let given = Hint::given(hint);
    let system = *ctx.dll_mut().system_hint.get_or_insert(Hint::system(given));
    if format.flags & TURNED != 0 {
        return Err(unsupported(api, GdiplusCase::TurnedText));
    }
    if format.digits.substitute == NATIONAL && !PLAIN_DIGITS.contains(&format.digits.language) && units.iter().any(|unit| (0x30..=0x39).contains(unit)) {
        return Err(unsupported(api, GdiplusCase::SubstitutedDigits));
    }
    let (file, face) = face_in(ctx, api, font.owner())?;
    let ruler = Ruler { size: em, cells, typographic: format.typographic };
    let place = Place { rect, align: format.align, line_align: format.line_align, clips: format.flags & NO_CLIP == 0 };
    let signs = signs(units, format.hotkey != 0);
    let text = Text { hint: given.absent(Absent::Unset, system), signs: &signs, font: (file, face), ruler, bold: font.emboldens(face), slanted: font.slants(face), marks: font.marks(face), format, place };
    let summed = if !order.laid && ruler.sums(dots) { text.summed().map_err(|case| unsupported(api, case))? } else { None };
    let (size, setting) = if let Some((size, widths)) = summed {
        (size, Setting::Summed(widths))
    } else {
        if file.reshapes(face) {
            return Err(unsupported(api, GdiplusCase::ReshapingFace));
        }
        if !ruler.is_measurable() {
            return Err(unsupported(api, GdiplusCase::OversizedText));
        }
        let (size, laid) = text.arranged().map_err(|case| unsupported(api, case))?;
        (size, Setting::Laid(laid))
    };
    take(&text, size, setting).map(|taken| Ok(Some(taken))).map_err(|case| unsupported(api, case))
}

/// ゲストの引数 (描く先, 文章, 長さ, フォント, 長方形, 並べ方) の、描く先と文章の頼み。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`objects::read_rows`] と [`read_text`] の拒むもの
/// - 後: 描く先かフォントが NULL なら InvalidParameter、長さが -1 より小さければ OutOfMemory の答え。並べ方が NULL なら既定の並べ方 @test(sake::guests gdipmeas::the_default_host_matches_windows) @test(sake::guests gdipstr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, Va, i32, u32, Va, u32)) -> Result<Result<(Graphics, Order), Reply>, End>)]
pub(super) fn order_of(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (graphics, text, length, font, rect, format): (u32, Va, i32, u32, Va, u32)) -> Result<Result<(Graphics, Order), Reply>, End> {
    let Ok(graphics) = objects::held_object::<Graphics>(ctx, api, graphics)? else { return Ok(Err(Status::InvalidParameter.reply())) };
    let Ok(font) = objects::held_object::<Font>(ctx, api, font)? else { return Ok(Err(Status::InvalidParameter.reply())) };
    let format = if format == 0 {
        Format::shared(Generic::Default)
    } else {
        match objects::held_object::<Format>(ctx, api, format)? {
            Ok(format) => format,
            Err(status) => return Ok(Err(status.reply())),
        }
    };
    if length < TO_THE_END {
        return Ok(Err(Status::OutOfMemory.reply()));
    }
    let rect = match objects::read_rows::<4>(ctx, api, (rect, 1))? {
        Ok(rows) => rows.first().copied().absent(Absent::Empty, [0; 4]).map(Real::from_bits),
        Err(reply) => return Ok(Err(reply)),
    };
    let units = match read_text(ctx, api, text, length)? {
        Ok(units) => units,
        Err(reply) => return Ok(Err(reply)),
    };
    // 縦横が同じ拡大の下の文章は、フォントと長方形を倍率だけ大きくした文章と同じ画素と寸法になる (guest/gdipzoomtext.golden)
    let Some((zoom, _)) = graphics.placing().uniform() else { return Err(unsupported(api, GdiplusCase::TransformedDrawing)) };
    let page = graphics.page.dots();
    let order = Order { units, hint: graphics.hint, font, format, dots: Zoomed { page, zoom }.dots(), em: font.sized(page), rect, laid: false };
    Ok(Ok((graphics, order)))
}
