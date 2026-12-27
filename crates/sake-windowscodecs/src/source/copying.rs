//! 源の画素をゲストへ写す。

use super::*;

/// CopyPixels の置き場。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Buffer {
    /// 行の幅。
    pub(crate) stride: u32,
    /// バイト数。
    pub(crate) size: u32,
}

impl Buffer {
    /// 形式 `format` の大きさ `extent` の画素が入ること (行の幅、大きさの順に見る)。
    ///
    /// # 契約
    /// - 拒む: 行の幅が足りなければ `InvalidArgument`、大きさが足りなければ `InsufficientBuffer`
    /// - 後: 全ての行が入る @kani(wic_buffers_hold_the_rows) @test(sake::guests wicedge::the_default_host_matches_windows)
    pub(crate) fn holds(self, format: Format, extent: Size) -> Result<(), Refusal> {
        let row = format.row_bytes(extent.width);
        wide_enough(row, self.stride)?;
        Lines { row, stride: self.stride, height: extent.height }.long_enough(self.size)
    }
}

/// 源 `this` の拒み方で確かめた矩形。`words` が `None` なら絵の全体。
///
/// # 契約
/// - 拒む: 源の種類ごとに、負の値・空・はみ出しを VALUEOVERFLOW か E_INVALIDARG で断る
/// - 後: 源の大きさに収まる空でない矩形 @test(sake::guests wicedge::the_default_host_matches_windows)
pub(super) fn placed(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, words: Words) -> Result<Rect, Halt> {
    match object(ctx, api, this)? {
        Object::Bitmap(bitmap) => match bitmap.pixels {
            Pixels::View(source) => placed(ctx, api, source, words),
            Pixels::Held(_) | Pixels::Section { .. } | Pixels::Pending(_) | Pixels::Guest(_) => Ok(inside(words, bitmap.size)?),
        },
        Object::Converter(converter) => {
            let ready = converter.ready()?;
            if ready.conversion.from() != ready.conversion.to() {
                extent(words)?;
            }
            placed(ctx, api, ready.source, words)
        }
        Object::Clipper(clipper) => {
            let clipper = clipper.as_ref().ok_or(Refusal::NotInitialized)?;
            Ok(clipped(words, clipper.rect.size)?)
        }
        Object::Turner(turner) => {
            let turner = turner.ready()?;
            extent(words)?;
            let under = facts(ctx, api, turner.source)?.size;
            placed(ctx, api, turner.source, turned(words, turner.turn, under))?;
            Ok(inside(words, turner.turn.size(under))?)
        }
        Object::Scaler(scaling) => {
            let scaling = scaling.ready()?;
            Ok(clipped(words, scaling.scaler.size())?)
        }
        Object::Decoder(_) => Ok(clipped(words, frame::shot(ctx, api, this)?.size)?),
        Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::GuestBitmap(_) => Err(unsupported(api, WindowscodecsCase::ForeignSource).into()),
        Object::Factory | Object::Palette(_) | Object::Lock(_) | Object::Stream(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) => Err(unsupported(api, WindowscodecsCase::NotWicObject).into()),
    }
}

/// CopyPixels の引数を物の順に確かめ、読む矩形を決める。`None` なら読む行が無い (S_OK)。
///
/// # 契約
/// - 拒む: 物の種類ごとの順の、最初の拒み
/// - 後: 絵に収まる矩形。読む行が無ければ `None` @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicconvert::the_default_host_matches_windows)
pub(crate) fn asked(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, words: Words, buffer: Buffer) -> Result<Option<Rect>, Halt> {
    let format = facts(ctx, api, this)?.format;
    let Buffer { stride, size } = buffer;
    match object(ctx, api, this)? {
        // 矩形、据え付け、行の幅、大きさの順。
        Object::Bitmap(bitmap) => {
            if let Pixels::View(source) = bitmap.pixels {
                return asked(ctx, api, source, words, buffer);
            }
            let rect = placed(ctx, api, this, words)?;
            bitmap.readable()?;
            buffer.holds(format, rect.size)?;
            Ok(Some(rect))
        }
        // 矩形、行の幅、大きさの順。
        Object::Clipper(_) | Object::Scaler(_) | Object::Decoder(_) => {
            let rect = placed(ctx, api, this, words)?;
            buffer.holds(format, rect.size)?;
            Ok(Some(rect))
        }
        // 同じ形式の変換器は源の CopyPixels そのもの。ほかは幅と高さの符号、行の幅、大きさ、源の矩形の順。
        Object::Converter(converter) => {
            let ready = converter.ready()?;
            if ready.conversion.from() == ready.conversion.to() {
                return asked(ctx, api, ready.source, words, buffer);
            }
            buffer.holds(format, extent(words)?)?;
            placed(ctx, api, ready.source, words).map(Some)
        }
        // 幅と高さの符号、大きさ、源の矩形、行の幅 (縦横を入れ替えるなら見ない) の順。
        Object::Turner(turner) => {
            let turn = turner.ready()?.turn;
            let extent = extent(words)?;
            let row = format.row_bytes(extent.width);
            Lines { row, stride, height: extent.height }.long_enough(size)?;
            if extent.height == 0 && !turn.swaps() && !turn.keeps() {
                return Ok(None);
            }
            let rect = placed(ctx, api, this, words)?;
            if !turn.swaps() {
                wide_enough(row, stride)?;
            }
            Ok(Some(rect))
        }
        Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::GuestBitmap(_) => Err(unsupported(api, WindowscodecsCase::ForeignSource).into()),
        Object::Factory | Object::Palette(_) | Object::Lock(_) | Object::Stream(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) => Err(unsupported(api, WindowscodecsCase::NotWicObject).into()),
    }
}

/// 詰めた一行を置き場の `at` に書く。`whole` でなければ、終わりのバイトの画素の無いビットは置き場のまま。
///
/// # 契約
/// - 拒む: 読めないか書けなければ access violation の答え
/// - 後: 行を書いた @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicguestconv::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Va, &[u8], (Format, u32), bool) -> Result<(), Halt>)]
pub(crate) fn pasted(ctx: &mut Ctx<'_, '_, Windowscodecs>, at: Va, line: &[u8], (format, width): (Format, u32), whole: bool) -> Result<(), Halt> {
    let kept = !sake_image::last_mask(format, width);
    if whole || kept == 0 {
        return write(ctx, at, line);
    }
    let row = row_len(format, width)?;
    let end = last_byte(row).ok_or(state("行の長さ"))?;
    let [old] = read::<[u8; 1]>(ctx, Va::new(Grid { at: at.get(), stride: 0 }.shifted(end).at))?;
    let mut line = line.to_vec();
    if let Some(last) = line.last_mut() {
        *last = Tail { old, kept }.over(*last);
    }
    write(ctx, at, &line)
}

/// [`copy_pixels`] の中身。
///
/// # 契約
/// - 拒む: [`copy_pixels`] の拒むもの
/// - 後: 置き場に画素を書いた @test(sake::guests wicedge::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, Va, Buffer, Va) -> Result<(), Halt>)]
pub(super) fn copied(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, rect: Va, buffer: Buffer, out: Va) -> Result<(), Halt> {
    const API: &str = "IWICBitmapSource::CopyPixels";
    let Facts { size, format, .. } = facts(ctx, API, this)?;
    given(out)?;
    let words = words_at(ctx, rect, size)?;
    let Some(rect) = asked(ctx, API, this, words, buffer)? else { return Ok(()) };
    // JPEG は、置き場の終わりが番地の終わりを越える大きさだと、読みも書きもしない。
    if frame::is_jpeg(ctx, this) && (Grid { at: out.get(), stride: buffer.stride }).overruns(buffer.size) {
        return Ok(());
    }
    let rows = rows(ctx, API, this, rect)?;
    laid(ctx, &rows, (format, rect.size.width), (out, buffer.stride))
}

/// 読んだ行を、行の幅 `stride` の置き場 `out` へ書く。
///
/// # 契約
/// - 拒む: 書けなければ access violation の答え
/// - 後: 行ごとに置き場に画素を書いた @test(sake::guests wicedge::the_default_host_matches_windows)
pub(crate) fn laid(ctx: &mut Ctx<'_, '_, Windowscodecs>, rows: &Rows, (format, width): (Format, u32), (out, stride): (Va, u32)) -> Result<(), Halt> {
    let row = row_len(format, width)?;
    let placed = Grid { at: out.get(), stride };
    for (y, line) in (0..).zip(rows.bytes.chunks(row.max(1))) {
        pasted(ctx, Va::new(placed.row(y)), line, (format, width), rows.whole)?;
    }
    Ok(())
}

/// 引数の WICRect の語。NULL なら絵の全体。
///
/// # 契約
/// - 拒む: 読めなければ access violation の答え
/// - 後: 矩形の四つの語 @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Va, Size) -> Result<[i32; 4], Halt>)]
pub(crate) fn words_at(ctx: &mut Ctx<'_, '_, Windowscodecs>, rect: Va, whole: Size) -> Result<Words, Halt> {
    let [x, y, width, height] = if rect.get() == 0 { [0, 0, whole.width, whole.height] } else { read::<[u32; 4]>(ctx, rect)? };
    Ok([x.cast_signed(), y.cast_signed(), width.cast_signed(), height.cast_signed()])
}

/// `this` がゲストの作った源の上の物なら、方法 `call` の答え。
///
/// # 契約
/// - 拒む: 実行を止める訳はその `End`
/// - 後: [`foreign::answered`] の答え。他の物なら `None` @test(sake::guests wicguest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, foreign::Call) -> Result<Option<Reply>, End>)]
pub(super) fn guest(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, call: foreign::Call) -> Result<Option<Reply>, End> {
    match foreign::answered(ctx, this, call) {
        Ok(reply) => Ok(reply),
        Err(Halt::Answer(reply)) => Ok(Some(reply)),
        Err(Halt::End(end)) => Err(end),
    }
}
