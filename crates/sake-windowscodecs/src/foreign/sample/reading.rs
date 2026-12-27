//! 源の画素を読んで色を採る。

use super::*;

/// 三度目の形式の後。
///
/// # 契約
/// - 拒む: CMYK の道と他の道で、色の空間の合わない形式は `UnsupportedPixelFormat`。大きすぎる大きさは `ValueOverflow`
/// - 後: 次の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(super) fn third(ctx: &mut Ctx<'_, '_, Windowscodecs>, asking: Asking, format: Format) -> Result<Reply, Halt> {
    let source = asking.start.source;
    let asking = Asking { format, ..asking };
    match asking.path {
        Path::Direct => {
            fits(format, Size { width: asking.wide, height: asking.high }, asking.wide)?;
            resolved(ctx, asking)
        }
        Path::Through => {
            if matches!(format, Format::Index(_)) {
                colored(ctx, asking, Step::Passed)
            } else {
                formatted(ctx, source, Step::Fourth(asking))
            }
        }
        Path::Inked => {
            if !matches!(format, Format::Cmyk32 | Format::Bgra32) {
                return Err(Refusal::UnsupportedPixelFormat.into());
            }
            measured(ctx, source, Step::Resized(asking))
        }
        Path::Converted => {
            if format == Format::Cmyk32 {
                return Err(Refusal::UnsupportedPixelFormat.into());
            }
            measured(ctx, source, Step::Resized(asking))
        }
    }
}

/// `size` の絵を、幅 `wide` の行の幅で写せること。
///
/// # 契約
/// - 拒む: 行の幅か絵の大きさが 32 ビットに収まらなければ `ValueOverflow`
/// - 後: 収まる @test(sake::guests wicguestpal::the_default_host_matches_windows)
pub(super) fn fits(format: Format, size: Size, wide: u32) -> Result<(), Refusal> {
    let stride = aligned(format.row_bytes(wide))?;
    turned::bounded(format, Size { width: wide, height: size.height.min(1) }, stride)?;
    turned::bounded(format, size, aligned(format.row_bytes(size.width))?)?;
    Ok(())
}

/// 全体を一回の CopyPixels で写す。
///
/// # 契約
/// - 拒む: ブロックを取れなければ `OutOfMemory`
/// - 後: CopyPixels の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
pub(super) fn whole(ctx: &mut Ctx<'_, '_, Windowscodecs>, asking: Asking) -> Result<Reply, Halt> {
    let Size { width, height } = asking.size;
    let step = aligned(asking.format.row_bytes(width))?;
    let bytes = Grid { at: 0, stride: step }.size(height).ok_or(Refusal::ValueOverflow)?;
    let block = ctx.heap_alloc_zeroed(bytes)?.ok_or(Refusal::OutOfMemory)?;
    let args = vec![Arg::Block(rect_bytes([0, 0, width, height])), Arg::Value(step), Arg::Value(bytes), Arg::Value(block)];
    let reading = Reading { asking, block, step, row: 0 };
    asked(ctx, asking.start.source, COPY_PIXELS, args, super::super::Step::Sample(Step::Copied(reading)))
}

/// 一行ずつの写しを始める。
///
/// # 契約
/// - 拒む: ブロックを取れなければ `OutOfMemory`
/// - 後: 始めの行の CopyPixels の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
pub(super) fn rows(ctx: &mut Ctx<'_, '_, Windowscodecs>, asking: Asking) -> Result<Reply, Halt> {
    let step = aligned(asking.format.row_bytes(asking.size.width))?;
    // 源が渡した行の幅の全てに書いても収まるように、最後の行の後ろにその分を空ける。
    let asked_stride = aligned(asking.format.row_bytes(asking.wide))?;
    let bytes = Grid { at: 0, stride: step }.size_before(asking.size.height, Grid { at: 0, stride: asked_stride }).ok_or(Refusal::ValueOverflow)?;
    let block = ctx.heap_alloc_zeroed(bytes)?.ok_or(Refusal::OutOfMemory)?;
    row(ctx, Reading { asking, block, step, row: 0 })
}

/// 次の行の CopyPixels。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: CopyPixels の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(super) fn row(ctx: &mut Ctx<'_, '_, Windowscodecs>, reading: Reading) -> Result<Reply, Halt> {
    let Reading { asking, block, step, row } = reading;
    let stride = aligned(asking.format.row_bytes(asking.wide))?;
    let at = Grid { at: block, stride: step }.row(row);
    let args = vec![Arg::Block(rect_bytes([0, row, asking.size.width, 1])), Arg::Value(stride), Arg::Value(stride), Arg::Value(at)];
    asked(ctx, asking.start.source, COPY_PIXELS, args, super::super::Step::Sample(Step::Copied(reading)))
}

/// CopyPixels の後: 次の行を読むか、色を選ぶ。
///
/// # 契約
/// - 拒む: 源の失敗はそのまま返し、パレットは前のまま
/// - 後: 次の行か、パレットの中身を絵の色から選んで S_OK @test(sake::guests wicguestpal::the_default_host_matches_windows)
pub(super) fn copied(ctx: &mut Ctx<'_, '_, Windowscodecs>, reading: Reading, result: u32) -> Result<Reply, Halt> {
    let Reading { asking, block, .. } = reading;
    let by_row = matches!(asking.path, Path::Inked | Path::Converted) && !crate::source::locks(ctx, asking.start.source);
    let rows_left = by_row && reading.row.saturating_add(1) < asking.size.height;
    if !failed(result) && rows_left {
        return row(ctx, Reading { row: reading.row.saturating_add(1), ..reading });
    }
    let chosen = if failed(result) { Ok(Reply::Return(result)) } else { built(ctx, reading).map(|()| Reply::Return(S_OK)) };
    dropped(ctx, asking.palette)?;
    ctx.heap_return(block, "パレットの源の置き場")?;
    chosen
}

/// 写した画素から色を選んで、パレットの中身にする。
///
/// # 契約
/// - 拒む: 索引の絵が色を持たなければ `PaletteUnavailable`。二度目の形式が索引でない 24bppBGR の道の索引の絵は `OutOfMemory`
/// - 後: パレットの中身は写した画素の色 @test(sake::guests wicguestpal::the_default_host_matches_windows)
pub(super) fn built(ctx: &mut Ctx<'_, '_, Windowscodecs>, reading: Reading) -> Result<(), Halt> {
    let Reading { asking, block, step, .. } = reading;
    let Asking { start, path, size, format, palette, indexed, .. } = asking;
    let colors = if matches!(format, Format::Index(_)) {
        // 作るビットマップがパレットを持たない形式で始まったとき、Windows は E_OUTOFMEMORY を返す。
        if matches!(path, Path::Direct) && !indexed {
            return Err(Refusal::OutOfMemory.into());
        }
        let colors = palette_at(ctx, API, palette)?;
        if colors.colors().is_empty() {
            return Err(Refusal::PaletteUnavailable.into());
        }
        Some(colors)
    } else {
        None
    };
    if format == Format::Cmyk32 && matches!(path, Path::Direct | Path::Through) {
        // CMYK でない形式を答えた後で CMYK と答える源。Windows がこの画素を色にする式は測れていない。
        return Err(unsupported(API, WindowscodecsCase::UnmeasuredFormat).into());
    }
    if matches!(path, Path::Inked) {
        inked(ctx)?;
    }
    let row = crate::source::row_len(format, size.width)?;
    let mut bytes = Vec::new();
    let held = Grid { at: block, stride: step };
    for y in 0..size.height {
        bytes.extend(read_many(ctx, Va::new(held.row(y)), row)?);
    }
    let count = sake::guest::host_len(start.count);
    let found = picked(format, colors.as_ref(), size.width, &bytes, count, start.transparent)?;
    loads::bitmap(ctx)?;
    set_palette_at(ctx, API, start.this, found)
}
