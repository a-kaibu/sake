//! IWICBitmapFrameEncode::WritePixels。画素はゲストのメモリから読み、流れへ書くのは殻に頼む。

use sake_image::Size;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Halt, Operation, Step};

use crate::answering::{Stop, given, settled};
use crate::refusal::Refusal;

use super::{Chosen, Container, Draft, Pixel, Tap};
use super::asking::{Next, State, Stepped, Supplied, Wanted, finished, mismatched};
use super::bmp::{Layout, headed};

#[cfg(test)]
mod tests;

/// WritePixels の呼び出しの、行の並べ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Lines {
    /// 行の数。
    count: u32,
    /// 次の行までのバイト数。
    stride: u32,
    /// 置き場のバイト数。
    size: u32,
}

/// 受け付けた行の、置く場所。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Placing {
    /// 書き出す画素の形式。
    pixel: Pixel,
    /// ファイルの並び。
    layout: Layout,
    /// 画素の前のバイト。
    head: Vec<u8>,
    /// 呼び出し元の一行から取るバイト数。
    taken: u32,
    /// 書く行の、流れの先頭からの位置。
    at: u64,
}

/// `draft` の絵が行 `lines` を受け付けるなら、大きさと形式と、書いた後の行の数。
///
/// # 契約
/// - 拒む: 大きさか形式が無ければ NOTINITIALIZED、0 行は E_INVALIDARG、残りより多い行は CODECTOOMANYSCANLINES、索引の形式で
///   絵の色もファイル全体の色 `shared` も無ければ PALETTEUNAVAILABLE (この順)
/// - 後: 書いた後の行の数は高さ以下 @test(rows_are_placed_from_the_bottom)
fn accepted(draft: &Draft, lines: Lines, shared: &[u32]) -> Result<(Size, Chosen, u32), Refusal> {
    let (Some(size), Some(pixel)) = (draft.size, draft.pixel) else { return Err(Refusal::NotInitialized) };
    given(lines.count)?;
    let after = draft.written.checked_add(lines.count).filter(|&after| after <= size.height).ok_or(Refusal::TooManyLines)?;
    if pixel.indexed() && draft.colors.is_empty() && shared.is_empty() {
        return Err(Refusal::PaletteUnavailable);
    }
    Ok((size, pixel, after))
}

/// 一行 `row` バイトの行が `lines` の置き場に収まるか。
///
/// # 契約
/// - 拒む: 32 ビットを超える大きさは VALUEOVERFLOW、一行に足りない stride は E_INVALIDARG、足りない置き場は
///   INSUFFICIENTBUFFER (この順)
/// - 後: 収まれば `Ok` @test(rows_are_placed_from_the_bottom)
fn fits(lines: Lines, row: u32) -> Result<(), Refusal> {
    lines.stride.checked_mul(lines.count).ok_or(Refusal::ValueOverflow)?;
    if lines.stride < row {
        return Err(Refusal::InvalidArgument);
    }
    let needed = u64::from(lines.stride).saturating_mul(u64::from(lines.count.saturating_sub(1))).saturating_add(u64::from(row));
    if u64::from(lines.size) < needed {
        return Err(Refusal::InsufficientBuffer);
    }
    Ok(())
}

/// `draft` の BMP に行 `lines` を置く場所。
///
/// # 契約
/// - 拒む: [`accepted`]・[`headed`]・[`fits`] の拒むもの (この順)
/// - 後: 取るバイト数は stride と pitch の小さいほうで、位置は下の行から数えた書く行の始まり @test(rows_are_placed_from_the_bottom)
fn placing(draft: &Draft, lines: Lines) -> Result<Placing, Refusal> {
    let (size, Chosen::Bmp(pixel), after) = accepted(draft, lines, &[])? else { return Err(Refusal::NotInitialized) };
    let (layout, head) = headed(size, pixel, (draft.density.absent(Absent::Unset, [0, 0]), draft.heading()), &draft.colors)?;
    fits(lines, layout.row)?;
    let below = u64::from(size.height.saturating_sub(after));
    let at = below.saturating_mul(u64::from(layout.pitch)).saturating_add(u64::from(layout.offset));
    Ok(Placing { pixel, layout, head, taken: lines.stride.min(layout.pitch), at })
}

/// 置き場 `from` から `lines` の行を `taken` バイトずつ読む。
fn read(guest: &mut Guest<'_>, mut from: Va, lines: Lines, taken: u32) -> Result<Vec<Vec<u8>>, Halt> {
    let mut rows = Vec::new();
    for _ in 0..lines.count {
        rows.push(guest.read_vec(from, sake_num::host_len(taken))?);
        from = from.wrapping_add(lines.stride);
    }
    Ok(rows)
}

/// BMP の行は、下から並べて一度に書く。
fn bitmap(state: &mut State<'_>, encoder: u32, lines: Lines, pixels: Va) -> Stepped {
    let encoding = state.encoding(encoder)?;
    let tap = encoding.sink();
    let planned = tap.and_then(|tap| {
        let draft = encoding.stage()?.draft()?;
        let placing = placing(draft, lines)?;
        let head = if draft.written == 0 { placing.head.clone() } else { Vec::new() };
        Ok((tap, placing, head))
    });
    let (tap, placing, head) = match planned {
        Ok(planned) => planned,
        Err(refusal) => return settled(Err(Stop::Refused(refusal))).map(Step::Done),
    };
    let mut rows = read(&mut state.guest, pixels, lines, placing.taken)?;
    for row in &mut rows {
        placing.pixel.store(row);
        row.resize(sake_num::host_len(placing.layout.pitch), 0);
    }
    rows.reverse();
    Ok(Step::Ask(Wanted::Emit { tap, header: head, at: placing.at, bytes: rows.concat() }, Next::Wrote { encoder, lines: lines.count }))
}

/// `draft` の PNG か JPEG か GIF に行 `lines` を足すときの、書き出し先と形式と、一行のバイト数。
fn planned(state: &mut State<'_>, encoder: u32, lines: Lines) -> Result<Result<(Tap, Chosen, u32), Refusal>, Halt> {
    let encoding = state.encoding(encoder)?;
    Ok(encoding.sink().and_then(|tap| {
        let (draft, book) = encoding.feeding()?;
        if draft.failed {
            return Err(Refusal::StreamWrite);
        }
        let (size, pixel, _) = accepted(draft, lines, book.global())?;
        let row = pixel.row(size.width).and_then(|row| u32::try_from(row).ok()).ok_or(Refusal::ValueOverflow)?;
        fits(lines, row)?;
        Ok((tap, pixel, row))
    }))
}

/// PNG と GIF の最初の行は、書き始めることを知らせてから足す。
fn streamed_start(state: &mut State<'_>, encoder: u32, lines: Lines, pixels: Va) -> Stepped {
    if let Err(refusal) = planned(state, encoder, lines)? {
        return settled(Err(Stop::Refused(refusal))).map(Step::Done);
    }
    let draft = state.encoding(encoder)?.stage().and_then(|stage| stage.draft()).map_err(|_| mismatched())?;
    if let Some(notice) = draft.announces() {
        let next = Next::Starting { encoder, count: lines.count, stride: lines.stride, size: lines.size, pixels };
        return Ok(Step::Ask(Wanted::Notice(notice), next));
    }
    streamed_lines(state, encoder, lines, pixels)
}

/// PNG と JPEG と GIF の行は上から書き手に足し、書き出せる分ができたら書く。
fn streamed_lines(state: &mut State<'_>, encoder: u32, lines: Lines, pixels: Va) -> Stepped {
    let (tap, pixel, row) = match planned(state, encoder, lines)? {
        Ok(planned) => planned,
        Err(refusal) => return settled(Err(Stop::Refused(refusal))).map(Step::Done),
    };
    let rows = read(&mut state.guest, pixels, lines, row)?.concat();
    let (draft, book) = state.encoding(encoder)?.feeding().map_err(|_| mismatched())?;
    let bytes = match pixel.fed(draft, book, rows)? {
        Ok(bytes) => bytes,
        Err(refusal) => return settled(Err(Stop::Refused(refusal))).map(Step::Done),
    };
    if bytes.is_empty() {
        draft.written = draft.written.saturating_add(lines.count);
        return Ok(finished());
    }
    let wanted = pixel.sent(draft, tap, bytes);
    Ok(Step::Ask(wanted, Next::Wrote { encoder, lines: lines.count }))
}

/// IWICBitmapFrameEncode::WritePixels。
pub struct WritePixels;

impl Operation for WritePixels {
    type Args = (ComObject, DataLength, DataLength, DataLength, Va);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: 絵でない物は `NotWicObject` で止まる。読めなければ access violation
    /// - 後: 置き場の NULL は E_INVALIDARG。BMP は [`placing`] の拒みの答えか、行を下から並べて書くことを頼む。行ごとに stride と
    ///   pitch の小さいほうを読み、置き場の大きさを越えても読む。PNG と JPEG は行を書き手に足し、書き出せる分があれば書くことを頼む
    ///   @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake::guests wicencpng::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::writing::tests::rows_are_written_bottom_up)
    fn start(mut state: State<'_>, (this, count, stride, size, pixels): Self::Args) -> Stepped {
        let owned = state.owner(this.0)?;
        let (encoder, container, stale) = (owned.encoder, owned.encoding.container, owned.stale());
        if pixels.get() == 0 {
            return settled(Err(Stop::Refused(Refusal::InvalidArgument))).map(Step::Done);
        }
        if stale {
            return settled(Err(Stop::Refused(Refusal::WrongState))).map(Step::Done);
        }
        let lines = Lines { count: count.0, stride: stride.0, size: size.0 };
        match container {
            Container::Bmp => bitmap(&mut state, encoder, lines, pixels),
            Container::Png | Container::Jpeg | Container::Gif => streamed_start(&mut state, encoder, lines, pixels),
        }
    }

    /// # 契約
    /// - 後: 書いた行を数えて S_OK @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::writing::tests::rows_are_written_bottom_up)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        let (encoder, lines) = match (next, supplied) {
            (Next::Wrote { encoder, lines }, Supplied::Done) => (encoder, lines),
            (Next::Wrote { encoder, lines }, Supplied::Lost) => {
                state.encoding(encoder)?.lost = true;
                (encoder, lines)
            }
            (Next::Starting { encoder, count, stride, size, pixels }, Supplied::Done) => {
                return streamed_lines(&mut state, encoder, Lines { count, stride, size }, pixels);
            }
            _ => return Err(mismatched()),
        };
        let draft = state.encoding(encoder)?.stage().and_then(|stage| stage.draft()).map_err(|_| mismatched())?;
        draft.failed = false;
        draft.written = draft.written.saturating_add(lines);
        Ok(finished())
    }
}
