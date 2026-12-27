//! 源の画素をゲストへ写す。

use super::*;
pub(crate) use sake_windowscodecs_core::source::Buffer;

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
