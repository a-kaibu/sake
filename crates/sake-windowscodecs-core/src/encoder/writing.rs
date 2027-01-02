//! IWICBitmapFrameEncode::WritePixels。画素はゲストのメモリから読み、流れへ書くのは殻に頼む。

use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::Va;
use sake_winapi::step::{Operation, Step};

use crate::answering::{Stop, given, settled};
use crate::refusal::Refusal;

use super::Draft;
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
    /// ファイルの並び。
    layout: Layout,
    /// 画素の前のバイト。
    head: Vec<u8>,
    /// 呼び出し元の一行から取るバイト数。
    taken: u32,
    /// 書く行の、流れの先頭からの位置。
    at: u64,
}

/// `draft` の絵が行 `lines` を受け付けるか。
///
/// # 契約
/// - 拒む: 大きさか形式が無ければ NOTINITIALIZED、0 行は E_INVALIDARG、残りより多い行は CODECTOOMANYSCANLINES、索引の形式で
///   パレットが無ければ PALETTEUNAVAILABLE、32 ビットを超える大きさは VALUEOVERFLOW、一行に足りない stride は E_INVALIDARG、
///   足りない置き場は INSUFFICIENTBUFFER (この順)
/// - 後: 取るバイト数は stride と pitch の小さいほうで、位置は下の行から数えた書く行の始まり @test(rows_are_placed_from_the_bottom)
fn placing(draft: &Draft, lines: Lines) -> Result<Placing, Refusal> {
    let (Some(size), Some(pixel)) = (draft.size, draft.pixel) else { return Err(Refusal::NotInitialized) };
    given(lines.count)?;
    let after = draft.written.checked_add(lines.count).filter(|&after| after <= size.height).ok_or(Refusal::TooManyLines)?;
    if pixel.indexed() && draft.colors.is_empty() {
        return Err(Refusal::PaletteUnavailable);
    }
    let (layout, head) = headed(size, pixel, draft.density, &draft.colors)?;
    lines.stride.checked_mul(lines.count).ok_or(Refusal::ValueOverflow)?;
    if lines.stride < layout.row {
        return Err(Refusal::InvalidArgument);
    }
    let needed = u64::from(lines.stride).saturating_mul(u64::from(lines.count.saturating_sub(1))).saturating_add(u64::from(layout.row));
    if u64::from(lines.size) < needed {
        return Err(Refusal::InsufficientBuffer);
    }
    let below = u64::from(size.height.saturating_sub(after));
    let at = below.saturating_mul(u64::from(layout.pitch)).saturating_add(u64::from(layout.offset));
    Ok(Placing { layout, head, taken: lines.stride.min(layout.pitch), at })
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
    /// - 後: 置き場の NULL は E_INVALIDARG、ほかは [`placing`] の拒みの答えか、行を下から並べて書くことを頼む。行ごとに
    ///   stride と pitch の小さいほうを読み、置き場の大きさを越えても読む @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::writing::tests::rows_are_written_bottom_up)
    fn start(mut state: State<'_>, (this, count, stride, size, pixels): Self::Args) -> Stepped {
        let (encoder, encoding) = state.owner(this.0)?;
        if pixels.get() == 0 {
            return settled(Err(Stop::Refused(Refusal::InvalidArgument))).map(Step::Done);
        }
        let lines = Lines { count: count.0, stride: stride.0, size: size.0 };
        let tap = encoding.sink();
        let planned = tap.and_then(|tap| {
            let draft = encoding.stage()?.draft()?;
            let placing = placing(draft, lines)?;
            let head = if draft.written == 0 { placing.head.clone() } else { Vec::new() };
            Ok((tap, placing, head, draft.pixel.ok_or(Refusal::NotInitialized)?))
        });
        let (tap, placing, head, pixel) = match planned {
            Ok(planned) => planned,
            Err(refusal) => return settled(Err(Stop::Refused(refusal))).map(Step::Done),
        };
        let mut rows = Vec::new();
        let mut from = pixels;
        for _ in 0..lines.count {
            let mut row = state.guest.read_vec(from, sake_num::host_len(placing.taken))?;
            pixel.store(&mut row);
            row.resize(sake_num::host_len(placing.layout.pitch), 0);
            rows.push(row);
            from = from.wrapping_add(lines.stride);
        }
        rows.reverse();
        Ok(Step::Ask(Wanted::Emit { tap, header: head, at: placing.at, bytes: rows.concat() }, Next::Wrote { encoder, lines: lines.count }))
    }

    /// # 契約
    /// - 後: 書いた行を数えて S_OK @test(sake::guests wicencbmp::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::writing::tests::rows_are_written_bottom_up)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        let (Next::Wrote { encoder, lines }, Supplied::Done) = (next, supplied) else { return Err(mismatched()) };
        let draft = state.encoding(encoder)?.stage().and_then(|stage| stage.draft()).map_err(|_| mismatched())?;
        draft.written = draft.written.saturating_add(lines);
        Ok(finished())
    }
}
