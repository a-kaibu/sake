//! 画素: ビットマップの描画、SetPixel・GetPixel。

use crate::win::gdi32::colorref::ColorRef;
use crate::win::cases::Gdi32Case;
use super::*;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

/// DC の論理の (x, y) へ、DIB のビットマップ `bitmap` の全体をそのまま写す (IPicture::Render の、絵と同じ大きさで
/// 上下を返さない描画)。
///
/// # 契約
/// - 拒む: `target` の拒む DC、DIB でないビットマップ、写す矩形の一部が DC の clip (面の外か DC の clip) で欠ける (Windows で
///   測っていない)、`blit` の拒むものは `End`
/// - 後: 矩形の画素を転送先の形式にして書く @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `blit` に従う
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, (i32, i32), Hgdi) -> Result<(), End>)]
pub(crate) fn draw_bitmap(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, (x, y): (i32, i32), bitmap: Hgdi) -> Result<(), End> {
    let target = draw_target(ctx, api, dc)?;
    let Some(Bitmap::Dib(dib)) = ctx.dll().bitmap(bitmap) else {
        return Err(unsupported(api, Gdi32Case::PictureNotDib));
    };
    let source = Pixels::Guest(dib.clone());
    let layout = source.layout();
    let area = area(api, &target.dc, x.cast_unsigned(), y.cast_unsigned(), layout.width(), layout.height())?;
    if target.clip.intersect(area).areas() != [area] {
        return Err(unsupported(api, Gdi32Case::DrawingClippedByDc));
    }
    blit(ctx, api, &target, area, (&source, (area.left.wrapping_neg(), area.top.wrapping_neg())), (SRCCOPY, &Pattern::Solid(0)))
}

/// DC の画素の (x, y) へ、ビットマップ `bitmap` の全体をそのまま写す (像の Static。DC の clip の外は描かない)。
///
/// # 契約
/// - 拒む: `draw_target` の拒む DC、ビットマップでないハンドルと既定の 1 ビットのビットマップ、`blit` の拒むものは `End`
/// - 後: clip の中の矩形の画素を転送先の形式にして書く @test(sake::guests dlgstart::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `blit` に従う
///
/// 篩型で絞らない: 位置はどの値でも (飽和する)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, (i64, i64), Hgdi) -> Result<(), End>)]
pub(in crate::win::gdi32) fn copy_bitmap(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, (x, y): (i64, i64), bitmap: Hgdi) -> Result<(), End> {
    let target = draw_target(ctx, api, dc)?;
    let source = match ctx.dll().bitmap(bitmap) {
        Some(Bitmap::Dib(dib)) => Pixels::Guest(dib.clone()),
        Some(Bitmap::Device(device)) => device_pixels(api, bitmap, device)?,
        Some(Bitmap::Default) | None => return Err(unsupported(api, Gdi32Case::DrawDefaultMonoBitmap)),
    };
    let Area { right: width, bottom: height, .. } = source.layout().bounds();
    let area = Area { left: x, top: y, right: x.saturating_add(width), bottom: y.saturating_add(height) };
    blit(ctx, api, &target, area, (&source, (x.saturating_neg(), y.saturating_neg())), (SRCCOPY, &Pattern::Solid(0)))
}

/// 転送元の矩形 `from` の画素を、行の順に転送先の形式の生の値にする。
///
/// # 契約
/// - 拒む: 帯を読めないか、`Conversion::row` が拒めば `End`
/// - 後: 矩形の画素を行の順に、転送先の形式の生の値にした列
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Pixels, Area, &Pixels) -> Result<Vec<u32>, End>)]
pub(super) fn source_pixels(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, source: &Pixels, from: Area, dest: &Pixels) -> Result<Vec<u32>, End> {
    let band = band_of(source, from)?;
    let coord = |value: i64| u32::try_from(value).map_err(|_| state("面の外の画素"));
    let (left, right) = (coord(from.left)?, coord(from.right)?);
    let mut conversion = Conversion::new(api, source, dest);
    let mut row = Vec::new();
    let count = crate::guest::host_len(right.saturating_sub(left)).saturating_mul(crate::guest::host_len(coord(from.bottom)?.saturating_sub(coord(from.top)?)));
    let mut pixels = Vec::with_capacity(count);
    if let Pixels::Device { bitmap, layout, .. } = source {
        // 装置のビットマップは画素の色の並びなので、帯のバイトにせずに直に読む。
        let Some(Bitmap::Device(device)) = ctx.dll().bitmap(*bitmap) else { return Err(state("装置のビットマップが無い")) };
        let width = crate::guest::host_len(layout.width());
        for y in coord(from.top)?..coord(from.bottom)? {
            let start = crate::guest::host_len(y).saturating_mul(width);
            let cells = start.saturating_add(crate::guest::host_len(left))..start.saturating_add(crate::guest::host_len(right));
            row.clear();
            row.extend(device.pixels.get(cells).ok_or(state("装置のビットマップの外の帯"))?.iter().map(|color| u32::from_le_bytes([color.blue, color.green, color.red, 0])));
            conversion.row(&row, &mut pixels)?;
        }
        return Ok(pixels);
    }
    let bytes = read_target_band(ctx, source, band)?;
    for y in coord(from.top)?..coord(from.bottom)? {
        band.read_row(&bytes, y, left..right, &mut row).ok_or(state("帯の外の画素"))?;
        conversion.row(&row, &mut pixels)?;
    }
    Ok(pixels)
}

/// 転送元の画素の生の値を転送先の形式の生の値にする変換。同じ形式 (8 ビットは同じ色表) なら生の値のまま、違えば
/// 色を通して変える (8 ビットの転送先は最も近い色の番号)。
///
/// 形式と色表の比べは作るときの一度だけで、色を通す変換は最後に見た値の答えを覚える (絵は同じ値が続くことが多く、
/// 色表の全ての色との距離を画素ごとに計算し直さない)。
pub(super) struct Conversion<'a> {
    api: &'static str,
    /// 転送元の形式と色表。
    from: (Depth, &'a [Quad]),
    /// 転送先の形式と色表。
    to: (Depth, &'a [Quad]),
    /// 転送元の色表の外の番号の画素の色 (`None` は扱わない)。
    outside: Option<Rgb>,
    /// 生の値と変えた値の組。生の値から決まる場所に置き、同じ場所の古い組は捨てる。同じ形式の変換では空。
    seen: Vec<Option<(u32, u32)>>,
}

/// [`Conversion`] が覚える組の数 (8 ビットの番号は全て別の場所に入る)。
const SEEN: usize = 256;

/// 形式と色表 `from` の生の値 `raw` を、色を通して形式と色表 `to` の値へ変える。
///
/// # 契約
/// - 拒む: 色表の外の番号の画素 (`outside` の色があれば拒まずその色) か、色表が空の転送先なら `End`
/// - 後: `raw` と、`to` の形式の値 (8 ビットは最も近い色の番号) の組
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&str, u32, (Depth, &[Quad]), (Depth, &[Quad]), Option<Rgb>) -> Result<(u32, u32), End>)]
fn convert(api: &'static str, raw: u32, from: (Depth, &[Quad]), to: (Depth, &[Quad]), outside: Option<Rgb>) -> Result<(u32, u32), End> {
    let color = from_raw(raw, from.0, from.1).or(outside).ok_or(unsupported(api, Gdi32Case::PixelOutsideColorTable))?;
    let value = to_raw(color, to.0, to.1).ok_or(unsupported(api, Gdi32Case::DibEmptyColorTable))?;
    Ok((raw, value))
}

impl<'a> Conversion<'a> {
    /// 画素 `from` から `to` への変換。
    ///
    /// # 契約
    /// - 後: 同じ形式 (色表の番号の形式は同じ色表) なら生の値のままの、違えば色を通す変換
    fn new(api: &'static str, from: &'a Pixels, to: &'a Pixels) -> Conversion<'a> {
        let (from, to) = ((from.layout().depth(), from.palette()), (to.layout().depth(), to.palette()));
        let same = from.0 == to.0 && (from.0.masks().is_some() || from.1 == to.1);
        Conversion { api, from, to, outside: None, seen: if same { Vec::new() } else { vec![None; SEEN] } }
    }

    /// メモリの DIB の画素 `from` から `to` への変換 (SetDIBitsToDevice)。
    ///
    /// # 契約
    /// - 後: 同じ直接色の形式なら生の値のまま、色表の番号の形式は色表が同じでも色を通し、色表の外の番号を黒 (guest/dibdevice.golden の index8.used10) にする変換 @test(sake::guests dibdevice::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&str, (Depth, &[Quad]), (Depth, &[Quad])) -> Conversion)]
    pub(super) fn of_memory(api: &'static str, from: (Depth, &'a [Quad]), to: (Depth, &'a [Quad])) -> Conversion<'a> {
        let same = from.0 == to.0 && from.0.masks().is_some();
        Conversion { api, from, to, outside: Some(device::BLACK), seen: if same { Vec::new() } else { vec![None; SEEN] } }
    }

    /// 生の値の並び `raws` を変えて `out` の後ろに足す。
    ///
    /// # 契約
    /// - 拒む: 色表の外の番号の画素 (`outside` の色があれば拒まずその色) か、色表が空の転送先なら `End`
    /// - 後: 値ごとに、同じ形式なら生の値のまま、違えば色を通して転送先の形式の値 (8 ビットは最も近い色の番号) を順に足す
    /// - 変える: self.seen, out
    /// - 失敗: 変えうる self.seen, out — 変えられた画素まで足す
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, &[u32], &mut Vec<u32>) -> Result<(), End>)]
    pub(super) fn row(&mut self, raws: &[u32], out: &mut Vec<u32>) -> Result<(), End> {
        if self.seen.is_empty() {
            out.extend_from_slice(raws);
            return Ok(());
        }
        for raw in raws {
            let [a, b, c, d] = raw.to_le_bytes();
            let slot = self.seen.get_mut(usize::from(a ^ b ^ c ^ d)).ok_or(state("覚えた画素の場所"))?;
            let kept = slot.unwrap_or((!*raw, 0));
            let (_, value) = if kept.0 == *raw { kept } else { convert(self.api, *raw, self.from, self.to, self.outside)? };
            *slot = Some((*raw, value));
            out.push(value);
        }
        Ok(())
    }
}

/// 転送元の DC と DIB。
///
/// # 契約
/// - 拒む: NULL か、`target` の拒むものは `End`
/// - 後: 転送元の DC と画素と clip
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, &str, u32) -> Result<Target, End>)]
pub(super) fn target_of_source(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, handle: u32) -> Result<Target, End> {
    if handle == 0 {
        return Err(unsupported(api, Gdi32Case::RopWithSourceNullDc));
    }
    draw_target(ctx, api, handle)
}

/// 論理の点の装置の座標。clip の外なら `None`。
///
/// # 契約
/// - 拒む: 装置の座標が clip の外なら `None`
/// - 後: 論理の点の装置の座標の 1×1 の矩形
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Target, u32, u32) -> Option<Area>)]
pub(super) fn point(target: &Target, x: u32, y: u32) -> Option<Area> {
    let (x, y) = target.dc.device(x.cast_signed(), y.cast_signed());
    target.clip.contains(x, y).then_some(Area::at(x, y, 1, 1))
}

/// # 契約
/// - 拒む: DC でない、PALETTEINDEX・PALETTERGB の色、色表が空の DIB、帯を読み書きできなければ `End`。clip の外なら CLR_INVALID
/// - 後: 画素を色の形式の値にし、書いた値の色 (形式で表せる色へ丸めた色) の COLORREF を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `paint` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn set_pixel(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, value): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "SetPixel";
    if let Some((bitmap, index)) = device_point(ctx, dc, x, y) {
        let Some(index) = index else { return Ok(Reply::Return(CLR_INVALID)) };
        let device = ctx.dll_mut().device_mut(bitmap).ok_or(state("装置のビットマップが無い"))?;
        if matches!(device.spare, crate::win::gdi32::Spare::Kept(_)) {
            return Err(unsupported(API, Gdi32Case::KeptSpareBytes));
        }
        let written = device::rounded(API, device.format, value)?;
        let pixel = device.pixels.get_mut(index).ok_or(state("装置のビットマップの外の画素"))?;
        *pixel = written;
        device.forget_spare(index..index.saturating_add(1));
        return Ok(Reply::Return(written.colorref()));
    }
    let target = draw_target(ctx, API, dc)?;
    let wanted = target.color(API, ColorRef(value))?;
    let Some(at) = point(&target, x, y) else { return Ok(Reply::Return(CLR_INVALID)) };
    let (depth, palette) = (target.pixels.layout().depth(), target.pixels.palette());
    // SetPixel は 1 bpp でも最近色。ペン描画の完全一致とは異なる (gdi.golden の dib1.setpixel.near)。
    let raw = if depth == Depth::Indexed1 { wanted.nearest(palette) } else { to_raw(wanted, depth, palette) };
    let raw = raw.ok_or(unsupported(API, Gdi32Case::DibEmptyColorTable))?;
    paint(ctx, &target.pixels, at, |_, _, _| Ok(raw))?;
    // 返すのは書いた画素の色 (形式で表せる色へ丸めた後)。
    let written = from_raw(raw, depth, palette).ok_or(state("書いた画素の色"))?;
    Ok(Reply::Return(written.colorref()))
}

/// # 契約
/// - 拒む: DC でない、色表の外の番号の画素、帯を読めなければ `End`。clip の外なら CLR_INVALID
/// - 後: 画素の色の COLORREF
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn get_pixel(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetPixel";
    if let Some((bitmap, index)) = device_point(ctx, dc, x, y) {
        let Some(index) = index else { return Ok(Reply::Return(CLR_INVALID)) };
        let Some(Bitmap::Device(device)) = ctx.dll().bitmap(bitmap) else { return Err(state("装置のビットマップが無い")) };
        let found = device.pixels.get(index).ok_or(state("装置のビットマップの外の画素"))?;
        return Ok(Reply::Return(found.colorref()));
    }
    let target = draw_target(ctx, API, dc)?;
    let Some(at) = point(&target, x, y) else { return Ok(Reply::Return(CLR_INVALID)) };
    let band = band_of(&target.pixels, at)?;
    let bytes = read_target_band(ctx, &target.pixels, band)?;
    let coord = |value: i64| u32::try_from(value).map_err(|_| state("面の外の画素"));
    let raw = band.get(&bytes, coord(at.left)?, coord(at.top)?).ok_or(state("帯の外の画素"))?;
    let found = from_raw(raw, target.pixels.layout().depth(), target.pixels.palette()).ok_or(unsupported(API, Gdi32Case::PixelOutsideColorTable))?;
    Ok(Reply::Return(found.colorref()))
}
