//! 形式と揺らしとパレットの選び方。

use super::*;

/// ディザを決め、CMYK と他の間なら最後のエラーを [`inked`] にする。
///
/// # 契約
/// - 拒む: 範囲の外のディザかパレットの種類は `InvalidArgument`
/// - 後: 変換に使うディザ @test(sake::guests wiccmyk::the_default_host_matches_windows) @test(sake::guests wicconvert::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを書くところで止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Format, Format, Asked) -> Result<Dither, Halt>)]
pub(crate) fn dithered(ctx: &mut Ctx<'_, '_, Windowscodecs>, from: Format, to: Format, asked: Asked) -> Result<Dither, Halt> {
    // CMYK の源は bgra32 にしてから、頼まれた形式へ変える。bgra32 が先なら、後の変換が無いのでディザとパレットの種類を見ない。
    if from == Format::Cmyk32 {
        inked(ctx)?;
    }
    let dither = chosen_dither(from, to, asked)?;
    if to == Format::Cmyk32 {
        inked(ctx)?;
    }
    Ok(dither)
}

/// 頼まれたディザ。CMYK の源を bgra32 にするだけなら、ディザとパレットの種類を見ない。
///
/// # 契約
/// - 拒む: 範囲の外のディザかパレットの種類は `InvalidArgument`
/// - 後: 変換に使うディザ @test(sake::guests wiccmyk::the_default_host_matches_windows) @test(sake::guests wicconvert::the_default_host_matches_windows)
pub(crate) const fn chosen_dither(from: Format, to: Format, asked: Asked) -> Result<Dither, Refusal> {
    let unseen = matches!((from, to), (Format::Cmyk32, Format::Bgra32));
    match (asked.kind <= 12, Dither::of(asked.dither)) {
        (true, Some(dither)) => Ok(dither),
        _ if unseen => Ok(Dither::None),
        _ => Err(Refusal::InvalidArgument),
    }
}

/// [`Order`] のディザとしきい値を決める。
///
/// # 契約
/// - 後: ディザと透明にする値の他は `order` のまま @test(sake::guests wicconvert::the_default_host_matches_windows)
pub(crate) const fn order_of(order: Order<'_>, dither: Dither, clear: u8) -> Order<'_> {
    Order { dither, clear, ..order }
}

/// 源のパレット `read` を使う変換と、CopyPalette の答え。
///
/// # 契約
/// - 拒む: 索引の形式へのパレットの拒みは [`chosen`]。渡したパレットがパレットでなければ `End`
/// - 後: 変換と CopyPalette の答え @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicguestconv::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Order, Asked, (Option<&Palette>, Option<Palette>)) -> Result<(Rc<Converting>, Shown), Halt>)]
pub(crate) fn converting(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, under: u32, order: Order<'_>, asked: Asked, (read, picked): (Option<&Palette>, Option<Palette>)) -> Result<(Rc<Converting>, Shown), Halt> {
    let (write, palette) = if let Format::Index(depth) = order.to {
        let (colors, shown) = chosen(ctx, api, under, asked, (entries(depth), picked))?;
        (Some(colors), shown)
    } else if asked.palette != 0 {
        palette_at(ctx, api, asked.palette)?;
        (None, Shown::Given(asked.palette))
    } else {
        (None, Shown::None)
    };
    let order = Order { source: read, target: write.as_ref(), ..order };
    Ok((Rc::new(Converting::new(order).map_err(refusal)?), palette))
}

/// 変換を作れない訳の、失敗の答え。
///
/// # 契約
/// - 後: 源のパレットは WINCODEC_ERR_PALETTEUNAVAILABLE、先のパレットと並べるディザは E_INVALIDARG @kani(wic_scaler_refusals_stop) @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicdither::the_default_host_matches_windows)
pub(crate) const fn refusal(refused: Refused) -> Refusal {
    match refused {
        Refused::SourcePalette => Refusal::PaletteUnavailable,
        Refused::TargetPalette | Refused::Pattern => Refusal::InvalidArgument,
    }
}

/// 索引の源を色にするパレット。索引でない源は `None`。
///
/// # 契約
/// - 拒む: 索引の源がパレットを持たないか、色が無ければ `PaletteUnavailable`
/// - 後: 今の源のパレットの写し @test(sake::guests wicwrap::the_default_host_matches_windows) @test(sake::guests wicscaler::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Format) -> Result<Option<Palette>, Halt>)]
pub(crate) fn source_palette(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, under: u32, from: Format) -> Result<Option<Palette>, Halt> {
    if !matches!(from, Format::Index(_)) {
        return Ok(None);
    }
    let palette = source::palette(ctx, api, under)?;
    if palette.colors().is_empty() { Err(Refusal::PaletteUnavailable.into()) } else { Ok(Some(palette)) }
}

/// 中央値分割のパレットに、しきい値があれば透明な黒を足す源の形式か (アルファを持つか、索引か、bgra32 にしてから読む CMYK)。
///
/// # 契約
/// - 後: 足すなら真 @test(sake::guests wicguestcutclear::the_default_host_matches_windows)
pub(crate) const fn clears(format: Format) -> bool {
    match format {
        Format::Bgra32 | Format::Pbgra32 | Format::Rgba32 | Format::Prgba32 | Format::Rgba64 | Format::Alpha8 | Format::Index(_) | Format::Cmyk32 => true,
        Format::BlackWhite | Format::Gray2 | Format::Gray4 | Format::Gray8 | Format::Gray16 | Format::Bgr555 | Format::Bgr565 | Format::Bgr24 | Format::Rgb24 | Format::Bgr32 | Format::Rgb32 | Format::Rgb48 => false,
    }
}

/// 索引の形式へ変えるときの色 (`most` 色まで) と、CopyPalette の答え。
///
/// # 契約
/// - 拒む: パレットを渡さずに種類が 0 か、決まったパレットの色が `most` 色より多ければ `InvalidArgument`。種類が 1 なら [`sampled`] の拒み
/// - 後: 渡したパレットが先で、`most` 色より多ければ切り詰めた写しを使う。種類が 1 なら絵の色から選び、しきい値が 0 でなければ透明な色を含める @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicpalette::the_default_host_matches_windows) @test(sake::guests wicdither::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Asked, (usize, Option<Palette>)) -> Result<(Palette, Shown), Halt>)]
pub(super) fn chosen(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, under: u32, asked: Asked, (most, picked): (usize, Option<Palette>)) -> Result<(Palette, Shown), Halt> {
    if asked.palette != 0 {
        let palette = palette_at(ctx, api, asked.palette)?;
        // 渡したパレットは、決まったパレットの色でも、渡した色として扱う (並べるディザを受けない)。
        let kept = palette.colors().get(..most).absent(Absent::PastEnd, palette.colors()).to_vec();
        let cut = Palette::custom(kept).ok_or(Refusal::InvalidArgument)?;
        let shown = if palette.colors().len() > most { Shown::Own(cut.clone()) } else { Shown::Given(asked.palette) };
        return Ok((cut, shown));
    }
    if asked.kind == 1 {
        // ゲストの作った源の色は、聞き終えた後で `picked` に来る。
        let palette = if let Some(palette) = picked {
            palette
        } else {
            let transparent = asked.threshold > 0.0 && clears(source::facts(ctx, api, under)?.format);
            sampled(ctx, api, under, most, transparent)?
        };
        return Ok((palette.clone(), Shown::Own(palette)));
    }
    let palette = Palette::predefined(sake_windowscodecs_core::palette::predefined_of(asked.kind).ok_or(Refusal::InvalidArgument)?, false);
    if palette.colors().len() > most {
        return Err(Refusal::InvalidArgument.into());
    }
    Ok((palette.clone(), Shown::Own(palette)))
}

/// 源から形式 `format` への変換を用意する。`clear` は、頼まれたしきい値から求めた透明にする値。
///
/// # 契約
/// - 拒む: 知らない形式は `ComponentNotFound`、範囲の外のディザかパレットの種類は `InvalidArgument`、パレットの無い索引の源は `PaletteUnavailable`、索引の形式へのパレットの拒みは [`chosen`]
/// - 後: 変換と CopyPalette の答え。CMYK と他の間なら最後のエラーは [`inked`] @test(sake::guests wiccmyk::the_default_host_matches_windows) @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Va, (Asked, u8)) -> Result<Ready, Halt>)]
pub(super) fn prepared(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, under: u32, format: Va, (asked, clear): (Asked, u8)) -> Result<Ready, Halt> {
    let to = format_at(ctx, api, format)?;
    let from = source::facts(ctx, api, under)?.format;
    let kind = object(ctx, api, under)?.kind();
    let order = Order { from, source: None, to, target: None, dither: Dither::None, clear: 0 };
    if from == to {
        return Ok(Ready { source: under, kind, conversion: Rc::new(Converting::new(order).map_err(refusal)?), errors: Errors::default(), palette: Shown::Source(under), outside: None });
    }
    let dither = dithered(ctx, from, to, asked)?;
    let read = source_palette(ctx, api, under, from)?;
    let (conversion, palette) = converting(ctx, api, under, order_of(order, dither, clear), asked, (read.as_ref(), None))?;
    Ok(Ready { source: under, kind, conversion, errors: Errors::default(), palette, outside: None })
}
