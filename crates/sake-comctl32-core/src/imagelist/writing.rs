//! `ImageList_Write`: 並びを流れへ書く。
//!
//! 日本語版の Windows 実機 (comctl32 5.82、guest/imagewrite.golden) で測った決まり:
//! - IStream の Write を、書いた数の出力先を NULL にして順に呼ぶ: 見出し 28、色の帯の BITMAPFILEHEADER 14、BITMAPINFOHEADER と色表、
//!   画素、マスクがあればマスクの帯の同じ三つ。帯は下の行からの無圧縮の DIB で、持てる数と混ぜる画像の枠を 4 枚ずつ並べた高さ。
//! - 見出しの Write の失敗は見ない。他の Write が失敗 (負の HRESULT) を返せばそこで FALSE。書いた数は確かめない。最後のエラーは変えない。
//! - 装置のビットマップの色の帯は 32 ビットで書く。
//! - 見出しの印に 0x1000 のある並び (流れから読んだ、マスクのある並び) は、終わりに 0 の 22 バイトも書く。

use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::strip::Grain;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_winapi::args::ImageList;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::Word;

use super::{FALSE, List, Lists, TRUE};
use crate::cases::Comctl32Case;
use crate::imagelist::reading::broken;
use crate::layout::expanse;
use crate::imagelist::making::SPARE;
use crate::stream::TAIL_LEN;

mod format;
#[cfg(test)]
mod tests;

pub use format::{Dib, dib, head};

/// IStream の表の中の Write の番号。
const WRITE: u32 = 4;
/// この印のある並びは、終わりの 22 バイトも書く。
const TAILED: u32 = 0x1000;

/// 途中の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 色の帯の画素を尋ねた。
    Colored(Writing),
    /// マスクの帯の画素を尋ねた。
    Masked(Writing),
    /// IStream::Write が戻った。
    Wrote(Writing),
}

/// 書く途中の状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Writing {
    /// IStream。
    pub stream: u32,
    /// まだ書いていない部分 (後ろから書く)。
    pub parts: Vec<Vec<u8>>,
    /// 今の Write が見出しか。
    pub heading: bool,
    /// 帯の大きさ。
    pub size: (u32, u32),
    /// 色の帯の画素のビット数。
    pub depth: u32,
    /// まだ画素を尋ねていないマスクの帯。
    pub mask: Option<Hgdi>,
    /// 終わりの 22 バイトを書くか。
    pub tailed: bool,
}

/// 外への頼み。
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    /// 帯のビットマップの左上から大きさ `size` の画素と色表を読む。
    Strip {
        /// ビットマップ。
        bitmap: Hgdi,
        /// 幅と高さ。
        size: (u32, u32),
    },
    /// IStream::Write を呼ぶ。
    Write(Invoke),
}

/// 帯から読んだもの。
#[derive(Debug, PartialEq, Eq)]
pub struct Read {
    /// 色表 (一色は青・緑・赤・0)。
    pub palette: Vec<u8>,
    /// 上の行からの画素の生の値。
    pub pixels: Vec<Option<u32>>,
}

/// 頼みの答え。
#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    /// [`Request::Strip`]。
    Strip(Read),
    /// IStream::Write の戻り値。
    Returned(Returned),
}

impl Ask for Request {
    type Reply = Told;
}

/// 帯の画素のビット数。
fn depth_of(grain: Grain) -> u32 {
    match grain {
        Grain::Section(depth) => u32::from(depth.bits()),
        Grain::Screen => 32,
        Grain::Mono => 1,
    }
}

/// 資源から作った並びが覚える ILC_* の印: 帯の画素のビット数 (DIB セクションのままの形 `section` が無ければ 4) と、マスクがあれば ILC_MASK。
pub(super) fn loaded_flags(section: Option<Grain>, masked: bool) -> u32 {
    section.map(depth_of).absent(Absent::Unset, 4) | u32::from(masked)
}

/// 次の部分を書く頼み。部分が残っていなければ TRUE。
fn write_next(guest: &mut Guest<'_>, mut writing: Writing) -> Result<Step<Request, Next>, Halt> {
    let Some(part) = writing.parts.pop() else { return Ok(Step::Done(Answer::new(TRUE))) };
    let len = sake_num::len32(part.len()).ok_or(broken("画像の並びの書き出しの大きさ"))?;
    let args = vec![Argument::Block(part), Argument::Value(len), Argument::Value(0)];
    let invoke = Invoke::method(guest, (sake_winapi::args::ComObject(writing.stream), Word::Narrow), sake_winapi::invoke::Slot(WRITE), args)?;
    Ok(Step::Ask(Request::Write(invoke), Next::Wrote(writing)))
}

/// 書き始め: 色の帯の画素を尋ねる。
fn begin(list: &List, stream: Va) -> Result<Step<Request, Next>, Halt> {
    let flags = list.flags.ok_or(Halt::Refused(Comctl32Case::ListWrite.into()))?;
    let (width, height) = expanse(list.size.into(), list.capacity.saturating_add(SPARE));
    let depth = depth_of(list.grain);
    let parts = vec![head(list, flags).to_vec()];
    let writing = Writing { stream: stream.get(), parts, heading: true, size: (width, height), depth, mask: list.mask, tailed: flags & TAILED != 0 };
    Ok(Step::Ask(Request::Strip { bitmap: list.image, size: (width, height) }, Next::Colored(writing)))
}

/// 読んだ帯の三つの部分を足す。白黒の帯の色表は黒と白。
fn gathered(writing: &mut Writing, depth: u32, read: Read) {
    let palette = if depth == 1 { vec![0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0] } else { read.palette };
    let pixels: Vec<u32> = read.pixels.into_iter().flatten().collect();
    writing.parts.extend(dib(Dib { size: writing.size, depth, palette, pixels }));
}

/// 読み終えた部分を書き始める。
fn written(guest: &mut Guest<'_>, mut writing: Writing) -> Result<Step<Request, Next>, Halt> {
    if writing.tailed {
        writing.parts.push(vec![0; sake_num::host_len(TAIL_LEN)]);
    }
    writing.parts.reverse();
    write_next(guest, writing)
}

/// `ImageList_Write(並び, IStream)`。
///
/// 並びが NULL なら FALSE。他は見出しと帯を IStream の Write で順に書いて TRUE (見出しより後の Write が失敗すれば FALSE)。
pub struct Write;

impl Operation for Write {
    type Args = (ImageList, Va);
    type State<'a> = Lists<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(state: Lists<'_>, (handle, stream): Self::Args) -> Result<Step<Request, Next>, Halt> {
        let Some(list) = state.list(handle)? else { return Ok(Step::Done(Answer::new(FALSE))) };
        if stream.get() == 0 {
            return Err(Halt::Refused(Comctl32Case::ListWrite.into()));
        }
        begin(list, stream)
    }

    fn resume(mut state: Lists<'_>, rest: Next, told: Told) -> Result<Step<Request, Next>, Halt> {
        match (rest, told) {
            (Next::Colored(mut writing), Told::Strip(read)) => {
                let depth = writing.depth;
                gathered(&mut writing, depth, read);
                if let Some(mask) = writing.mask {
                    return Ok(Step::Ask(Request::Strip { bitmap: mask, size: writing.size }, Next::Masked(writing)));
                }
                written(&mut state.guest, writing)
            }
            (Next::Masked(mut writing), Told::Strip(read)) => {
                gathered(&mut writing, 1, read);
                written(&mut state.guest, writing)
            }
            (Next::Wrote(mut writing), Told::Returned(returned)) => {
                if !writing.heading && returned.value.cast_signed() < 0 {
                    return Ok(Step::Done(Answer::new(FALSE)));
                }
                writing.heading = false;
                write_next(&mut state.guest, writing)
            }
            _ => Err(broken("画像の並びの書き出しの続きと答え")),
        }
    }
}
