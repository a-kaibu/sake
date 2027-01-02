//! `ImageList_DrawIndirect` の指定を読む。
//!
//! 日本語版の Windows 実機 (comctl32 5.82、guest/drawindirect.golden) で測った決まり:
//! - cbSize は dwRop までか、全ての欄の大きさだけを受ける。他は何も描かず FALSE (最後のエラーは変えない)。
//! - xBitmap・yBitmap は画像の枠の左上からのずれで、帯のビットマップの中なら隣の画像も描く。cx・cy が 0 なら、そのずれから画像の端まで。

use sake_winapi::args::ImageList;
use sake_winapi::portable::DrawParamsAt;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::Word;

use super::{BLEND, FALSE, IMAGE, Job, MASK, Next, advance, begin};
use crate::cases::Comctl32Case;
use crate::imagelist::Lists;
use crate::imagelist::ink::{Request, Told};

const API: &str = "ImageList_DrawIndirect";
/// dwRop の転送の方法で描く (ILD_ROP)。
const ROP: u32 = 0x40;
/// 重ねの番号の欄 (ILD_OVERLAYMASK)。
const OVERLAY: u32 = 0xF00;

/// 番地の幅ごとの、構造体の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sizes {
    /// dwRop まで。
    pub short: u32,
    /// 全ての欄。
    pub full: u32,
}

/// 幅 `width` の構造体の大きさ。
pub(super) const fn sizes(width: Word) -> Sizes {
    match width {
        Word::Narrow => Sizes { short: 56, full: 68 },
        Word::Wide => Sizes { short: 72, full: 88 },
    }
}

/// dwRop までの語 `words` から、並びと描く頼み。語の数が合わなければ `None`。
pub(super) fn request(width: Word, words: &[u32]) -> Option<(ImageList, Job)> {
    let (list, index, dc, rest) = match (width, words) {
        (Word::Narrow, [_, list, index, dc, rest @ ..]) | (Word::Wide, [_, _, list, _, index, _, dc, _, rest @ ..]) => (*list, *index, *dc, rest),
        _ => return None,
    };
    let [x, y, cx, cy, left, top, back, fore, style, _rop] = <[u32; 10]>::try_from(rest).ok()?;
    let at = (x.cast_signed(), y.cast_signed());
    let from = (left.cast_signed(), top.cast_signed());
    Some((ImageList(list), Job { index, dc, at, size: (cx, cy), from, back, fore, style }))
}

/// 測っていない指定か。`side` は画像の大きさ。
pub(super) fn unmeasured(job: &Job, side: (i32, i32)) -> bool {
    let ropped = job.style & ROP != 0 && job.style & (BLEND | MASK | IMAGE) != 0;
    let cut = job.from != (0, 0) || job.size != (0, 0);
    let bad = |asked: u32, from: i32, own: i32| asked.cast_signed() < 0 || (asked == 0 && !(0..own).contains(&from));
    ropped || (job.style & OVERLAY != 0 && cut) || bad(job.size.0, job.from.0, side.0) || bad(job.size.1, job.from.1, side.1)
}

/// `ImageList_DrawIndirect(IMAGELISTDRAWPARAMS)`。
///
/// 大きさの欄が dwRop までか全ての欄の大きさでなければ FALSE。他は ImageList_DrawEx と同じで、画像の中の xBitmap・yBitmap から描く。
pub struct DrawIndirect;

impl Operation for DrawIndirect {
    type Args = (DrawParamsAt,);
    type State<'a> = Lists<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(mut state: Lists<'_>, (params,): Self::Args) -> Result<Step<Request, Next>, Halt> {
        let width = params.width();
        let [given] = state.guest.words::<1>(params.at())?;
        let Sizes { short, full } = sizes(width);
        if given != short && given != full {
            return Ok(Step::Done(Answer::new(FALSE)));
        }
        let bytes = state.guest.read_vec(params.at(), sake_num::host_len(short))?;
        let words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
        let Some((handle, job)) = request(width, &words) else { return Err(Halt::Refused(Comctl32Case::DrawParams.into())) };
        if state.list(handle)?.is_some_and(|list| unmeasured(&job, (list.size[0].cast_signed(), list.size[1].cast_signed()))) {
            return Err(Halt::Refused(Comctl32Case::DrawParams.into()));
        }
        begin(&state, API, handle, job)
    }

    fn resume(state: Lists<'_>, rest: Next, told: Told) -> Result<Step<Request, Next>, Halt> {
        advance(state, API, rest, told)
    }
}
