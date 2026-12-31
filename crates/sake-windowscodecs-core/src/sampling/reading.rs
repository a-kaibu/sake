//! 源の画素を読んで色を採る。

use sake_image::{Format, Palette, Size};
use sake_winapi::guest::Va;
use sake_winapi::invoke::Argument;
use sake_winapi::step::{Halt, Step};

use super::asking::{colored, resolved};
use super::types::{Asking, Colored, Next, Path, Reading};
use super::{COPY_PIXELS, State, Stepped, Wanted, misplaced, overflow, release};
use crate::answering::{Stop, foreign};
use crate::buffer::aligned;
use crate::cases::WindowscodecsCase;
use crate::grid::Grid;
use crate::guestly::{ask_format, ask_size, called, failed, rect_block};
use crate::object::Object;
use crate::palette::picked;
use crate::refusal::{Refusal, code};
use crate::source::locks;
use crate::source::pixels::row_len;
use crate::turned;

/// 三度目の形式の後。
pub(super) fn third(state: &mut State<'_>, asking: Asking, format: Format) -> Stepped {
    let source = asking.start.source;
    let asking = Asking { format, ..asking };
    match asking.path {
        Path::Direct => {
            fits(format, Size { width: asking.wide, height: asking.high }, asking.wide)?;
            resolved(state, asking)
        }
        Path::Through => {
            if matches!(format, Format::Index(_)) {
                colored(state, asking, Colored::Passed)
            } else {
                ask_format(&mut state.guest, (source, state.word), Next::Fourth(asking))
            }
        }
        Path::Inked => {
            if !matches!(format, Format::Cmyk32 | Format::Bgra32) {
                return Err(Refusal::UnsupportedPixelFormat.into());
            }
            ask_size(&mut state.guest, (asking.start.source, state.word), Next::Resized(asking))
        }
        Path::Converted => {
            if format == Format::Cmyk32 {
                return Err(Refusal::UnsupportedPixelFormat.into());
            }
            ask_size(&mut state.guest, (asking.start.source, state.word), Next::Resized(asking))
        }
    }
}

/// `size` の絵を、幅 `wide` の行の幅で写せること。
pub(super) fn fits(format: Format, size: Size, wide: u32) -> Result<(), Refusal> {
    let stride = aligned(format.row_bytes(wide))?;
    turned::bounded(format, Size { width: wide, height: size.height.min(1) }, stride)?;
    turned::bounded(format, size, aligned(format.row_bytes(size.width))?)?;
    Ok(())
}

/// 全体を一回で写すときの、行の間隔とバイト数。
fn area(asking: Asking) -> Result<(u32, u32), Stop> {
    let step = aligned(asking.format.row_bytes(asking.size.width))?;
    let bytes = Grid { at: 0, stride: step }.size(asking.size.height).ok_or_else(overflow)?;
    Ok((step, bytes))
}

/// 全体を一回の CopyPixels で写すブロックを頼む。
pub(super) fn whole(asking: Asking) -> Stepped {
    let (_, bytes) = area(asking)?;
    Ok(Step::Ask(Wanted::Block(bytes), Next::Whole(asking)))
}

/// 一行ずつ写すブロックを頼む。
pub(super) fn rows(asking: Asking) -> Stepped {
    let step = aligned(asking.format.row_bytes(asking.size.width))?;
    // 源が渡した行の幅の全てに書いても収まるように、最後の行の後ろにその分を空ける。
    let asked_stride = aligned(asking.format.row_bytes(asking.wide))?;
    let bytes = Grid { at: 0, stride: step }.size_before(asking.size.height, Grid { at: 0, stride: asked_stride }).ok_or_else(overflow)?;
    Ok(Step::Ask(Wanted::Block(bytes), Next::Rows(asking, step)))
}

/// ブロックを取った後: 画素を写させる。
pub(super) fn allocated(state: &mut State<'_>, next: Next, block: Option<u32>) -> Stepped {
    let block = block.ok_or(Refusal::OutOfMemory)?;
    match next {
        Next::Whole(asking) => {
            let Size { width, height } = asking.size;
            let (step, bytes) = area(asking)?;
            let args = vec![rect_block([0, 0, width, height]), Argument::Value(step), Argument::Value(bytes), Argument::Value(block)];
            let reading = Reading { asking, block, step, row: 0 };
            called(&mut state.guest, (asking.start.source, state.word), COPY_PIXELS, args, Next::Copied(reading))
        }
        Next::Rows(asking, step) => row(state, Reading { asking, block, step, row: 0 }),
        Next::First(_) | Next::Asked(..) | Next::Second(..) | Next::Made(..) | Next::Early(_) | Next::Size(_) | Next::Converting(_) | Next::Resized(_) | Next::Third(_) | Next::Palette(_) | Next::Passed(_) | Next::Fourth(_) | Next::Again(_) | Next::Resolution(_) | Next::Copied(_) | Next::Done(_) => Err(misplaced()),
    }
}

/// 次の行の CopyPixels。
fn row(state: &mut State<'_>, reading: Reading) -> Stepped {
    let Reading { asking, block, step, row } = reading;
    let stride = aligned(asking.format.row_bytes(asking.wide))?;
    let at = Grid { at: block, stride: step }.row(row);
    let args = vec![rect_block([0, row, asking.size.width, 1]), Argument::Value(stride), Argument::Value(stride), Argument::Value(at)];
    called(&mut state.guest, (asking.start.source, state.word), COPY_PIXELS, args, Next::Copied(reading))
}

/// CopyPixels の後: 次の行を読むか、色を選んでパレットの中身にし、後始末を頼む。
pub(super) fn copied(state: &mut State<'_>, reading: Reading, result: u32) -> Stepped {
    let Reading { asking, block, .. } = reading;
    let by_row = matches!(asking.path, Path::Inked | Path::Converted) && !locks(state.objects, asking.start.source);
    let rows_left = by_row && reading.row.saturating_add(1) < asking.size.height;
    if !failed(result) && rows_left {
        return row(state, Reading { row: reading.row.saturating_add(1), ..reading });
    }
    let (value, inked, loaded) = if failed(result) {
        (result, false, false)
    } else {
        match built(state, reading) {
            Ok(inked) => (0, inked, true),
            // 大きすぎる行と変えられない色の断りは、色を読み終えた後で返る。
            Err(Stop::Refused(refusal)) => (code(refusal), asking.path == Path::Inked, false),
            Err(halted @ Stop::Halted(_)) => return Err(halted),
        }
    };
    if asking.palette == 0 && block == 0 {
        return Ok(release(0, value));
    }
    Ok(Step::Ask(Wanted::Finish { palette: asking.palette, block, inked, loaded }, Next::Done(value)))
}

/// 写した画素から色を選んで、パレットの中身にする。CMYK の道を読んだかを返す。
///
/// 索引の絵が色を持たなければ `PaletteUnavailable`、二度目の形式が索引でない 24bppBGR の道の索引の絵は `OutOfMemory`。
fn built(state: &mut State<'_>, reading: Reading) -> Result<bool, Stop> {
    let Reading { asking, block, step, .. } = reading;
    let Asking { start, path, size, format, palette, indexed, .. } = asking;
    let colors = if matches!(format, Format::Index(_)) {
        // 作るビットマップがパレットを持たない形式で始まったとき、Windows は E_OUTOFMEMORY を返す。
        if matches!(path, Path::Direct) && !indexed {
            return Err(Refusal::OutOfMemory.into());
        }
        let Some(Object::Palette(colors)) = state.objects.kind_ref(palette) else { return Err(foreign().into()) };
        if colors.colors().is_empty() {
            return Err(Refusal::PaletteUnavailable.into());
        }
        Some(colors.clone())
    } else {
        None
    };
    if format == Format::Cmyk32 && matches!(path, Path::Direct | Path::Through) {
        // CMYK でない形式を答えた後で CMYK と答える源。Windows がこの画素を色にする式は測れていない。
        return Err(Halt::Refused(WindowscodecsCase::UnmeasuredFormat.into()).into());
    }
    let row = row_len(format, size.width)?;
    let mut bytes = Vec::new();
    let held = Grid { at: block, stride: step };
    for y in 0..size.height {
        bytes.extend(state.guest.read_vec(Va::new(held.row(y)), row)?);
    }
    let count = usize::try_from(start.count).map_err(|_| Refusal::ValueOverflow)?;
    let found = picked(format, colors.as_ref(), size.width, &bytes, count, start.transparent)?;
    set(state, start.this, found)?;
    Ok(matches!(path, Path::Inked))
}

/// 呼んだ側のパレット `this` の中身を `palette` にする。
fn set(state: &mut State<'_>, this: u32, palette: Palette) -> Result<(), Stop> {
    let Some(Object::Palette(held)) = state.objects.kind_mut(this) else { return Err(foreign().into()) };
    *held = palette;
    Ok(())
}
