//! 見出しの塊から絵の形を決める。

use super::*;

/// 見出しの言う、1 画素のビット数と、組み込んだ順に並ぶか。
///
/// # 契約
/// - 拒む: 見出しが無ければ `Header`
/// - 後: 上の通り。知らない色の種類は灰色とみなす (先に [`described`] が拒む) @test(a_stream_is_told_apart)
pub(super) fn lines(found: &Chunks<'_>) -> Result<(u32, bool), Unread> {
    let Some([.., depth, kind, _, _, laced]) = found.header else { return Err(Fault::Header.into()) };
    let samples = match kind {
        2 => Color::Rgb,
        4 => Color::GrayAlpha,
        6 => Color::Rgba,
        3 => Color::Index,
        _ => Color::Gray,
    }
    .samples();
    Ok((u32::from(depth).wrapping_mul(samples), laced == 1))
}

/// 拾った塊の絵。
///
/// # 契約
/// - 拒む: [`read`] と同じ
/// - 後: [`read`] と同じ @test(pictures_match_the_measured_files)
pub(super) fn described(found: &Chunks<'_>) -> Result<(Picture, u64), Unread> {
    let Some([w0, w1, w2, w3, h0, h1, h2, h3, depth, kind, _, _, laced]) = found.header else { return Err(Fault::Header.into()) };
    let size = Size { width: u32::from_be_bytes([w0, w1, w2, w3]), height: u32::from_be_bytes([h0, h1, h2, h3]) };
    let color = match (kind, depth) {
        (0, 1 | 2 | 4 | 8 | 16) => Color::Gray,
        (2, 8 | 16) => Color::Rgb,
        (3, 1 | 2 | 4 | 8) => Color::Index,
        (4, 8 | 16) => Color::GrayAlpha,
        (6, 8 | 16) => Color::Rgba,
        _ => return Err(Fault::Header.into()),
    };
    if laced > 1 {
        return Err(Fault::Header.into());
    }
    if size.width == 0 || size.height == 0 {
        return Err(Fault::Empty.into());
    }
    if size.width > LARGEST || size.height > LARGEST {
        return Err(Fault::Pixels.into());
    }
    let layout = Layout::new(color, depth, found.clear)?;
    let palette = match color {
        Color::Index => Some(indexed(found.palette, found.clear.absent(Absent::Omitted, &[])).ok_or(Fault::Header)?),
        Color::Gray => layout.gray_palette(),
        Color::Rgb | Color::GrayAlpha | Color::Rgba => None,
    };
    let bits = u32::from(depth).wrapping_mul(color.samples());
    let raw = if laced == 1 { woven(found, size, bits) } else { straight(found, size, bits) }?;
    let mut rows = Rows::new(layout.row(&raw.blank));
    for (y, row) in raw.held {
        rows.put(y, layout.row(&row));
    }
    let rest = u64::try_from(found.rest(palette.is_some())).map_err(|_| Fault::Header)?;
    Ok((Picture { size, format: layout.format, resolution: resolution(found.density), palette, pixels: Ok(rows), reads: found.reads() }, rest))
}

/// 解像度の塊の、1 インチの画素の数。
///
/// # 契約
/// - 後: 単位がメートルなら 0.0254 を掛けて単精度に丸めた数、塊が無いか単位が違えば 96 @test(pictures_match_the_measured_files)
pub(super) fn resolution(density: Option<[u8; 9]>) -> [f64; 2] {
    match density {
        Some([x0, x1, x2, x3, y0, y1, y2, y3, 1]) => {
            [[x0, x1, x2, x3], [y0, y1, y2, y3]].map(|meter| single(f64::from(u32::from_be_bytes(meter)) * 0.0254))
        }
        Some(_) | None => [96.0; 2],
    }
}

/// 最も近い単精度の数。
///
/// # 契約
/// - 後: 2 の 29 乗より 1 大きい数を掛けて引き戻すと、53 ビットの下の 29 ビットが丸めて落ちる @test(meters_are_rounded_to_single_precision)
pub(crate) const fn single(value: f64) -> f64 {
    let scaled = value * 536_870_913.0;
    scaled - (scaled - value)
}

/// パレットの塊と、番目ごとの透明度の塊のパレット。
///
/// # 契約
/// - 拒む: 色が 1 から 256 でなければ `None` @test(pictures_match_the_measured_files)
/// - 後: 3 バイトずつの色。透明度の塊より後の色は不透明 @test(pictures_match_the_measured_files)
pub(super) fn indexed(palette: Option<&[u8]>, alphas: &[u8]) -> Option<Palette> {
    let mut colors = Vec::new();
    let mut alphas = alphas.iter().copied();
    for &[red, green, blue] in palette?.as_chunks::<3>().0 {
        colors.push(u32::from_le_bytes([blue, green, red, alphas.next().absent(Absent::PastEnd, 255)]));
    }
    if colors.is_empty() { None } else { Palette::custom(colors) }
}

/// 透明色の塊の色。
///
/// # 契約
/// - 拒む: 透明色を持たない種類の色と、長さの合わない塊は `None` @test(pictures_match_the_measured_files)
/// - 後: 標本ごとの 16 ビット。16 ビットより浅い灰色は 1 バイトの塊も 2 バイトを超える塊も受け、8 ビットの三色は下のバイトだけを見る @test(pictures_match_the_measured_files)
pub(super) fn key(color: Color, depth: u8, clear: &[u8]) -> Option<[u16; 3]> {
    match color {
        Color::Gray => {
            let high = *clear.first()?;
            let fits = if depth == 16 { clear.len() == 2 } else { true };
            fits.then(|| [u16::from_be_bytes([high, clear.get(1).copied().absent(Absent::PastEnd, 0)]); 3])
        }
        Color::Rgb => {
            let [r1, r0, g1, g0, b1, b0] = <[u8; 6]>::try_from(clear).ok()?;
            let high = |byte: u8| if depth == 8 { 0 } else { byte };
            Some([[high(r1), r0], [high(g1), g0], [high(b1), b0]].map(u16::from_be_bytes))
        }
        Color::Index | Color::GrayAlpha | Color::Rgba => None,
    }
}
