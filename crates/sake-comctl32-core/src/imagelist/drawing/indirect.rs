//! `ImageList_DrawIndirect` の指定を読む。
//!
//! 日本語版の Windows 実機 (comctl32 5.82、guest/drawindirect.golden) で測った決まり:
//! - cbSize は dwRop までか、全ての欄の大きさだけを受ける。他は何も描かず FALSE (最後のエラーは変えない)。
//! - xBitmap・yBitmap は画像の枠の左上からのずれで、帯のビットマップの中なら隣の画像も描く。cx・cy が 0 なら、そのずれから画像の端まで。
//!   重ねは同じずれから、重ねの覚えた大きさで描く。負の cx は BitBlt と同じで、左へその幅の矩形になる。
//! - dwRop は ILD_ROP と ILD_IMAGE か、ILD_ROP と ILD_MASK (背景の色なし) のときだけ効く。fState は効かない。

use sake_gdi32_core::strip::Stamp;
use sake_geom::{Point, Size};
use sake_winapi::args::ImageList;
use sake_winapi::portable::DrawParamsAt;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::Word;

use super::{BLEND, FALSE, IMAGE, Job, MASK, Next, TRANSPARENT, advance, back_of, begin};
use crate::cases::Comctl32Case;
use crate::imagelist::ink::{Request, Told};
use crate::imagelist::{List, Lists};
use crate::pixels::CLR_NONE;

const API: &str = "ImageList_DrawIndirect";
/// dwRop の転送の方法で描く (ILD_ROP)。
pub(super) const ROP: u32 = 0x40;
/// 重ねの番号の欄 (ILD_OVERLAYMASK)。
const OVERLAY: u32 = 0xF00;

/// 描ける dwRop の写し方 (SRCCOPY・SRCAND・SRCPAINT・SRCINVERT)。
pub(super) const fn transfer_of(rop: u32) -> Option<Stamp> {
    match rop {
        0x00CC_0020 => Some(Stamp::Copy),
        0x0088_00C6 => Some(Stamp::And),
        0x00EE_0086 => Some(Stamp::Or),
        0x0066_0046 => Some(Stamp::Xor),
        _ => None,
    }
}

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

/// dwRop までの語から読んだ指定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Asked {
    /// 並び。
    pub list: ImageList,
    /// 描く頼み。
    pub job: Job,
    /// 指定の幅 (符号付き)。
    pub cx: i32,
}

/// dwRop までの語 `words` から指定を読む。語の数が合わなければ `None`。
pub(super) fn request(width: Word, words: &[u32]) -> Option<Asked> {
    let [list, index, dc, x, y, cx, cy, left, top, back, fore, style, rop] = match width {
        Word::Narrow => {
            let [_, list, index, dc, x, y, cx, cy, left, top, back, fore, style, rop] = <[u32; 14]>::try_from(words).ok()?;
            [list, index, dc, x, y, cx, cy, left, top, back, fore, style, rop]
        }
        Word::Wide => {
            let [_, _, list, _, index, _, dc, _, x, y, cx, cy, left, top, back, fore, style, rop] = <[u32; 18]>::try_from(words).ok()?;
            [list, index, dc, x, y, cx, cy, left, top, back, fore, style, rop]
        }
    };
    // 負の幅は、左上からその幅だけ左の矩形。
    let (wide, across) = (cx.cast_signed().min(0), cx.cast_signed().unsigned_abs());
    let at = Point { x: x.cast_signed().saturating_add(wide), y: y.cast_signed() };
    let from = Point { x: left.cast_signed().saturating_add(wide), y: top.cast_signed() };
    let job = Job { index, dc, at, size: Size { width: across, height: cy }, from, back, fore, style, rop };
    Some(Asked { list: ImageList(list), job, cx: cx.cast_signed() })
}

/// 描く前の指定の、測っていないもの。`list` は描く並び、`cx` は指定の幅 (符号付き)。
pub(super) fn unmeasured(job: &Job, cx: i32, list: &List) -> bool {
    let [wide, high] = list.size.map(u32::cast_signed);
    let rest = |asked: u32, from: i32, own: i32| asked == 0 && !(0..own).contains(&from);
    let negative = (cx < 0 && job.style & (BLEND | OVERLAY) != 0) || job.size.height.cast_signed() < 0;
    let outside = rest(job.size.width, job.from.x, wide) || rest(job.size.height, job.from.y, high);
    negative || outside || (job.style & ROP != 0 && ropped(job, list))
}

/// ILD_ROP のある指定のうち、測っていないもの。
const fn ropped(job: &Job, list: &List) -> bool {
    let (image, mask) = (job.style & IMAGE != 0, job.style & MASK != 0);
    if !image && !mask {
        return false;
    }
    // 背景の色のある ILD_MASK はマスクを写すので、dwRop と組む形を測っていない。
    let copied = mask && list.mask.is_some() && back_of(list, job) != CLR_NONE && job.style & TRANSPARENT == 0;
    (image && mask) || job.style & (BLEND | OVERLAY) != 0 || copied || (transfer_of(job.rop).is_none() && (image || list.mask.is_some()))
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
        let Some(Asked { list: handle, job, cx }) = request(width, &words) else { return Err(Halt::Refused(Comctl32Case::DrawParams.into())) };
        if state.list(handle)?.is_some_and(|list| unmeasured(&job, cx, list)) {
            return Err(Halt::Refused(Comctl32Case::DrawParams.into()));
        }
        begin(&state, API, handle, job)
    }

    fn resume(state: Lists<'_>, rest: Next, told: Told) -> Result<Step<Request, Next>, Halt> {
        advance(state, API, rest, told)
    }
}
